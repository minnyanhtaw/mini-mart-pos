<?php

namespace App\Http\Controllers\Api;

use App\Http\Controllers\Controller;
use App\Models\Customer;
use App\Models\CustomerCreditLedger;
use App\Models\Payment;
use App\Models\Sale;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\DB;
use Illuminate\Validation\ValidationException;

class CustomerController extends Controller
{
    public function index(Request $request): JsonResponse
    {
        $q = Customer::query();

        if ($request->filled('search')) {
            $q->where('name', 'like', "%{$request->string('search')}%");
        }

        if ($request->string('credit_status')->toString() === 'due') {
            $q->where('outstanding_balance', '>', 0);
        } elseif ($request->string('credit_status')->toString() === 'clear') {
            $q->where('outstanding_balance', 0);
        }

        $sort = in_array($request->string('sort')->toString(), ['name', 'created_at', 'outstanding_balance'], true)
            ? $request->string('sort')->toString() : 'name';
        $dir = $request->string('dir')->toString() === 'desc' ? 'desc' : 'asc';
        $q->orderBy($sort, $dir);

        if ($request->boolean('all')) {
            return response()->json(['data' => $q->get()]);
        }

        return response()->json($q->paginate($request->integer('per_page', 10))->withQueryString());
    }

    public function store(Request $request): JsonResponse
    {
        $data = $this->validateData($request);
        $opening = $request->validate(['opening_balance' => ['nullable', 'integer', 'min:0']]);
        $openingBalance = (int) ($opening['opening_balance'] ?? 0);

        $customer = DB::transaction(function () use ($data, $openingBalance, $request) {
            $created = Customer::create(array_merge($data, ['outstanding_balance' => $openingBalance]));
            if ($openingBalance > 0) {
                CustomerCreditLedger::create([
                    'customer_id' => $created->id,
                    'user_id' => $request->user()->id,
                    'type' => 'opening',
                    'amount' => $openingBalance,
                    'balance_after' => $openingBalance,
                    'note' => 'စတင်အကြွေးကျန်ငွေ',
                ]);
            }

            return $created;
        });

        return response()->json($customer, 201);
    }

    public function show(Customer $customer): JsonResponse
    {
        return response()->json($customer);
    }

    public function update(Request $request, Customer $customer): JsonResponse
    {
        $customer->update($this->validateData($request, $customer->id));

        return response()->json($customer);
    }

    public function destroy(Customer $customer): JsonResponse
    {
        $customer->delete();

        return response()->json(['message' => 'Deleted']);
    }

    public function statement(Customer $customer, Request $request): JsonResponse
    {
        $dueSales = Sale::query()
            ->where('customer_id', $customer->id)
            ->where('payment_status', 'due')
            ->where('due_amount', '>', 0)
            ->orderByDesc('id')
            ->limit(50)
            ->get(['id', 'invoice_no', 'grand_total', 'paid_amount', 'due_amount', 'payment_status', 'created_at']);

        return response()->json([
            'customer' => $customer,
            'summary' => [
                'outstanding_balance' => (int) $customer->outstanding_balance,
                'credit_limit' => (int) $customer->credit_limit,
                'due_sales_total' => (int) $dueSales->sum('due_amount'),
                'total_repaid' => (int) Payment::query()->where('customer_id', $customer->id)->where('type', 'repayment')->sum('amount'),
            ],
            'ledgers' => $customer->creditLedgers()->with('user:id,name')->latest()->limit($request->integer('per_page', 50))->get(),
            'due_sales' => $dueSales,
        ]);
    }

    public function repayment(Request $request, Customer $customer): JsonResponse
    {
        $data = $request->validate([
            'amount' => ['required', 'integer', 'min:1'],
            'method' => ['required', 'string', 'in:cash,card,transfer'],
            'reference' => ['nullable', 'string', 'max:100'],
            'note' => ['nullable', 'string', 'max:1000'],
        ]);

        $result = DB::transaction(function () use ($customer, $data, $request) {
            $locked = Customer::query()->whereKey($customer->id)->lockForUpdate()->firstOrFail();
            if ($data['amount'] > (int) $locked->outstanding_balance) {
                throw ValidationException::withMessages(['amount' => ['ပမာဏ ကြွေးလက်ကျန်ထက် ပိုနေပါသည်']]);
            }

            $remaining = (int) $data['amount'];
            $dueSales = Sale::query()
                ->where('customer_id', $locked->id)
                ->where('payment_status', 'due')
                ->where('due_amount', '>', 0)
                ->orderBy('id')
                ->lockForUpdate()
                ->get();

            $payments = [];
            foreach ($dueSales as $sale) {
                if ($remaining <= 0) {
                    break;
                }
                $apply = min($remaining, (int) $sale->due_amount);
                $sale->due_amount -= $apply;
                $sale->paid_amount += $apply;
                if ($sale->due_amount <= 0) {
                    $sale->payment_status = 'paid';
                }
                $sale->save();
                $payments[] = Payment::create([
                    'sale_id' => $sale->id,
                    'customer_id' => $locked->id,
                    'user_id' => $request->user()->id,
                    'amount' => $apply,
                    'method' => $data['method'],
                    'reference' => $data['reference'] ?? null,
                    'type' => 'repayment',
                    'note' => $data['note'] ?? ('အကြွေးဆပ်ငွေ '.$sale->invoice_no),
                ]);
                $remaining -= $apply;
            }

            if ($remaining > 0) {
                $payments[] = Payment::create([
                    'customer_id' => $locked->id,
                    'user_id' => $request->user()->id,
                    'amount' => $remaining,
                    'method' => $data['method'],
                    'reference' => $data['reference'] ?? null,
                    'type' => 'repayment',
                    'note' => $data['note'] ?? 'အကြွေးဆပ်ငွေ',
                ]);
            }

            $locked->decrement('outstanding_balance', (int) $data['amount']);
            $locked->refresh();
            CustomerCreditLedger::create([
                'customer_id' => $locked->id,
                'user_id' => $request->user()->id,
                'type' => 'repayment',
                'amount' => -(int) $data['amount'],
                'balance_after' => (int) $locked->outstanding_balance,
                'reference_type' => Payment::class,
                'reference_id' => $payments[0]->id,
                'note' => $data['note'] ?? 'အကြွေးဆပ်ငွေ',
            ]);

            return ['customer' => $locked, 'payments' => $payments];
        });

        return response()->json([
            'customer' => $result['customer'],
            'payments' => $result['payments'],
            'payment' => $result['payments'][0],
        ], 201);
    }

    private function validateData(Request $request, ?int $id = null): array
    {
        return $request->validate([
            'name' => ['required', 'string', 'max:255'],
        ]);
    }
}
