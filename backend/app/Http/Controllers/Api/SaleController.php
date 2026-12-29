<?php

namespace App\Http\Controllers\Api;

use App\Http\Controllers\Controller;
use App\Models\Casts\CostMath;
use App\Models\Customer;
use App\Models\CustomerCreditLedger;
use App\Models\Payment;
use App\Models\Product;
use App\Models\Sale;
use App\Models\SaleItem;
use App\Models\StockMovement;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\DB;
use Illuminate\Validation\ValidationException;

class SaleController extends Controller
{
    public function index(Request $request): JsonResponse
    {
        $q = Sale::query()->with(['customer:id,name,phone', 'user:id,name'])->withCount('items');

        if ($request->filled('search')) {
            $s = $request->string('search');
            $q->where(function ($w) use ($s) {
                $w->where('invoice_no', 'like', "%{$s}%")
                    ->orWhereHas('customer', fn ($c) => $c->where('name', 'like', "%{$s}%")->orWhere('phone', 'like', "%{$s}%"));
            });
        }
        if ($request->filled('status')) {
            $q->where('status', $request->string('status'));
        }
        if ($request->filled('payment_status')) {
            $q->where('payment_status', $request->string('payment_status'));
        }
        if ($request->filled('customer_id')) {
            $q->where('customer_id', $request->integer('customer_id'));
        }
        if ($request->filled('sale_type')) {
            $q->where('sale_type', $request->string('sale_type'));
        }
        if ($request->filled('date_from')) {
            $q->whereDate('created_at', '>=', $request->string('date_from'));
        }
        if ($request->filled('date_to')) {
            $q->whereDate('created_at', '<=', $request->string('date_to'));
        }

        $sort = in_array($request->string('sort')->toString(), ['created_at', 'grand_total', 'invoice_no'], true)
            ? $request->string('sort')->toString() : 'created_at';
        $dir = $request->string('dir')->toString() === 'asc' ? 'asc' : 'desc';
        $q->orderBy($sort, $dir);

        if ($request->boolean('all')) {
            $sales = $q->get();
            foreach ($sales as $sale) {
                $this->salePayload($sale);
            }

            return response()->json(['data' => $sales, 'total' => $sales->count()]);
        }

        return response()->json($q->paginate($request->integer('per_page', 10))->withQueryString());
    }

    public function store(Request $request): JsonResponse
    {
        $data = $this->validateData($request);

        $sale = DB::transaction(function () use ($data, $request) {
            $products = Product::query()->with('productUnits')->whereKey(collect($data['items'])->pluck('product_id'))->lockForUpdate()->get()->keyBy('id');
            $lines = [];
            $reserved = [];
            $subtotal = 0;

            foreach ($data['items'] as $item) {
                $product = $products->get($item['product_id']);
                if (! $product) {
                    throw ValidationException::withMessages(['items' => ['ပစ္စည်း မတွေ့ရှိပါ']]);
                }

                $unitId = $item['unit_id'] ?? $product->unit_id;
                $conversion = 1;
                $defaultPrice = (int) $product->selling_price;
                $baseCost = CostMath::quantCost($product->purchase_price ?? '0');
                $unitCost = $baseCost;
                $factors = $product->unitConversionFactors();
                if ($unitId !== $product->unit_id) {
                    $productUnit = $product->productUnits->firstWhere('unit_id', $unitId);
                    if (! $productUnit) {
                        throw ValidationException::withMessages(['items' => ['ယူနစ် မမှန်ပါ: '.$product->name]]);
                    }
                    $conversion = $factors[$unitId] ?? 1;
                    $defaultPrice = (int) ($productUnit->selling_price ?? 0);
                    $unitCost = $productUnit->purchase_price !== null
                        ? CostMath::quantCost($productUnit->purchase_price)
                        : CostMath::multiply($baseCost, $conversion);
                }
                $baseQuantity = $item['quantity'] * $conversion;
                $reserved[$product->id] = ($reserved[$product->id] ?? 0) + $baseQuantity;
                if ($product->stock < $reserved[$product->id]) {
                    throw ValidationException::withMessages(['items' => ['လက်ကျန်မလုံလောက်ပါ: '.$product->name]]);
                }

                $unitPrice = $item['unit_price'] ?? $defaultPrice;
                $lineDiscount = $item['discount_amount'] ?? 0;
                $gross = $unitPrice * $item['quantity'];
                if ($lineDiscount > $gross) {
                    throw ValidationException::withMessages(['items' => ['လျှော့ဈေး မမှန်ပါ: '.$product->name]]);
                }
                $lineTotal = $gross - $lineDiscount;
                $subtotal += $lineTotal;
                $lines[] = [
                    'product' => $product,
                    'unit_id' => $unitId,
                    'quantity' => $item['quantity'],
                    'base_quantity' => $baseQuantity,
                    'unit_price' => $unitPrice,
                    'cost_price' => $unitCost,
                    'discount_amount' => $lineDiscount,
                    'line_total' => $lineTotal,
                ];
            }

            $saleDiscount = $data['discount_amount'] ?? 0;
            if ($saleDiscount > $subtotal) {
                throw ValidationException::withMessages(['discount_amount' => ['လျှော့ဈေး စုစုပေါင်းထက် ပိုနေပါသည်']]);
            }
            $grandTotal = $subtotal - $saleDiscount;
            $splitPayments = $data['payments'] ?? null;
            $appliedSplit = null;
            if ($splitPayments !== null) {
                $splitTotal = array_sum(array_column($splitPayments, 'amount'));
                $paidAmount = $splitTotal;
                $changeAmount = max(0, $splitTotal - $grandTotal);
                $overpayment = $changeAmount;
                $appliedSplit = $splitPayments;
                for ($i = count($appliedSplit) - 1; $i >= 0 && $overpayment > 0; $i--) {
                    $deduct = min((int) $appliedSplit[$i]['amount'], $overpayment);
                    $appliedSplit[$i]['amount'] = (int) $appliedSplit[$i]['amount'] - $deduct;
                    $overpayment -= $deduct;
                }
                $appliedSplit = array_values(array_filter($appliedSplit, fn ($p) => $p['amount'] > 0));
            } else {
                $paidAmount = $data['paid_amount'] ?? (($data['payment_method'] ?? null) === 'credit' ? 0 : $grandTotal);
                $changeAmount = max(0, $paidAmount - $grandTotal);
            }
            $dueAmount = max(0, $grandTotal - $paidAmount);
            $appliedPayment = min($paidAmount, $grandTotal);

            $customer = null;
            if ($dueAmount > 0 || ($data['payment_method'] ?? null) === 'credit') {
                if (empty($data['customer_id'])) {
                    throw ValidationException::withMessages(['customer_id' => ['အကြွေးရောင်းရန် ဖောက်သည် ရွေးချယ်ပါ']]);
                }
                $customer = Customer::query()->whereKey($data['customer_id'])->lockForUpdate()->first();
                if (! $customer) {
                    throw ValidationException::withMessages(['customer_id' => ['ဖောက်သည် မတွေ့ရှိပါ']]);
                }
                if ($dueAmount > 0 && $customer->credit_limit > 0 && ($customer->outstanding_balance + $dueAmount) > $customer->credit_limit) {
                    throw ValidationException::withMessages(['customer_id' => ['အကြွေးကန့်သတ်ချက် ကျော်လွန်နေပါသည်']]);
                }
            }

            $sale = Sale::create([
                'invoice_no' => $this->generateInvoiceNo(),
                'customer_id' => $data['customer_id'] ?? null,
                'user_id' => $request->user()->id,
                'status' => 'completed',
                'sale_type' => in_array($data['sale_type'] ?? 'retail', ['retail', 'wholesale'], true) ? ($data['sale_type'] ?? 'retail') : 'retail',
                'subtotal' => $subtotal,
                'discount_amount' => $saleDiscount,
                'grand_total' => $grandTotal,
                'paid_amount' => $paidAmount,
                'due_amount' => $dueAmount,
                'change_amount' => $changeAmount,
                'payment_status' => $dueAmount > 0 ? 'due' : 'paid',
                'note' => $data['note'] ?? null,
            ]);

            foreach ($lines as $line) {
                $product = $line['product'];
                SaleItem::create([
                    'sale_id' => $sale->id,
                    'product_id' => $product->id,
                    'unit_id' => $line['unit_id'],
                    'quantity' => $line['quantity'],
                    'unit_price' => $line['unit_price'],
                    'cost_price' => $line['cost_price'],
                    'discount_amount' => $line['discount_amount'],
                    'line_total' => $line['line_total'],
                ]);
                $updated = Product::query()
                    ->whereKey($product->id)
                    ->where('stock', '>=', $line['base_quantity'])
                    ->decrement('stock', $line['base_quantity']);
                if ($updated === 0) {
                    throw ValidationException::withMessages(['items' => ['လက်ကျန်မလုံလောက်ပါ: '.$product->name]]);
                }
                $product->stock = (int) $product->stock - $line['base_quantity'];
                StockMovement::create([
                    'product_id' => $product->id,
                    'user_id' => $request->user()->id,
                    'type' => 'sale',
                    'quantity' => -$line['base_quantity'],
                    'unit_cost' => $line['cost_price'],
                    'conversion_factor' => 1,
                    'purchase_quantity' => -$line['base_quantity'],
                    'purchase_unit_cost' => $line['cost_price'],
                    'total_cost' => CostMath::totalCost(-$line['base_quantity'], $line['cost_price']),
                    'reference_type' => Sale::class,
                    'reference_id' => $sale->id,
                    'note' => $sale->invoice_no,
                ]);
            }

            if ($appliedSplit !== null) {
                foreach ($appliedSplit as $payment) {
                    Payment::create([
                        'sale_id' => $sale->id,
                        'customer_id' => $sale->customer_id,
                        'user_id' => $request->user()->id,
                        'amount' => $payment['amount'],
                        'method' => $payment['method'],
                        'type' => 'sale',
                        'reference' => $sale->invoice_no,
                    ]);
                }
            } elseif ($appliedPayment > 0) {
                $method = $data['payment_method'] ?? 'cash';
                Payment::create([
                    'sale_id' => $sale->id,
                    'customer_id' => $sale->customer_id,
                    'user_id' => $request->user()->id,
                    'amount' => $appliedPayment,
                    'method' => $method === 'credit' ? 'cash' : $method,
                    'type' => 'sale',
                    'reference' => $sale->invoice_no,
                ]);
            }

            if ($dueAmount > 0 && $customer) {
                $customer->increment('outstanding_balance', $dueAmount);
                $customer->refresh();
                CustomerCreditLedger::create([
                    'customer_id' => $customer->id,
                    'user_id' => $request->user()->id,
                    'type' => 'sale',
                    'amount' => $dueAmount,
                    'balance_after' => (int) $customer->outstanding_balance,
                    'reference_type' => Sale::class,
                    'reference_id' => $sale->id,
                    'note' => $sale->invoice_no,
                ]);
            }

            return $sale;
        });

        return response()->json($this->salePayload($sale), 201);
    }

    public function show(Sale $sale): JsonResponse
    {
        return response()->json($this->salePayload($sale));
    }

    public function destroy(Sale $sale): JsonResponse
    {
        DB::transaction(function () use ($sale) {
            foreach ($sale->items as $item) {
                $product = Product::query()->find($item->product_id);
                if ($product) {
                    $movement = StockMovement::query()
                        ->where('reference_type', Sale::class)
                        ->where('reference_id', $sale->id)
                        ->where('product_id', $item->product_id)
                        ->where('type', 'sale')
                        ->first();
                    $baseQuantity = $movement ? abs((int) $movement->quantity) : (int) $item->quantity;
                    $returnUnitCost = CostMath::quantCost($product->purchase_price ?? '0');
                    $product->increment('stock', $baseQuantity);
                    StockMovement::create([
                        'product_id' => $product->id,
                        'user_id' => $sale->user_id,
                        'type' => 'return',
                        'quantity' => $baseQuantity,
                        'unit_cost' => $returnUnitCost,
                        'conversion_factor' => 1,
                        'purchase_quantity' => $baseQuantity,
                        'purchase_unit_cost' => $returnUnitCost,
                        'total_cost' => CostMath::totalCost($baseQuantity, $returnUnitCost),
                        'reference_type' => Sale::class,
                        'reference_id' => $sale->id,
                        'note' => 'Void '.$sale->invoice_no,
                    ]);
                }
            }

            if ($sale->customer_id && $sale->due_amount > 0) {
                $customer = Customer::query()->whereKey($sale->customer_id)->lockForUpdate()->first();
                if ($customer) {
                    $revert = min((int) $sale->due_amount, (int) $customer->outstanding_balance);
                    if ($revert > 0) {
                        $customer->decrement('outstanding_balance', $revert);
                        $customer->refresh();
                        CustomerCreditLedger::create([
                            'customer_id' => $customer->id,
                            'user_id' => $sale->user_id,
                            'type' => 'void',
                            'amount' => -$revert,
                            'balance_after' => (int) $customer->outstanding_balance,
                            'reference_type' => Sale::class,
                            'reference_id' => $sale->id,
                            'note' => 'Void '.$sale->invoice_no,
                        ]);
                    }
                }
            }

            $sale->payments()->where('type', 'sale')->delete();
            $sale->delete();
        });

        return response()->json(['message' => 'Deleted']);
    }

    private function salePayload(Sale $sale): Sale
    {
        return $sale->load([
            'customer:id,name,phone,outstanding_balance',
            'user:id,name',
            'items.product:id,name,sku,barcode,image_path',
            'items.unit:id,name',
            'payments.user:id,name',
        ]);
    }

    private function generateInvoiceNo(): string
    {
        do {
            $invoiceNo = 'INV-'.now()->format('Ymd').'-'.str_pad((string) random_int(1, 99999), 5, '0', STR_PAD_LEFT);
        } while (Sale::query()->where('invoice_no', $invoiceNo)->exists());

        return $invoiceNo;
    }

    private function validateData(Request $request): array
    {
        return $request->validate([
            'customer_id' => ['nullable', 'exists:customers,id'],
            'payment_method' => ['nullable', 'string', 'in:cash,card,transfer,credit'],
            'discount_amount' => ['nullable', 'integer', 'min:0'],
            'paid_amount' => ['nullable', 'integer', 'min:0'],
            'payments' => ['nullable', 'array', 'min:1'],
            'payments.*.method' => ['required', 'string', 'in:cash,card,transfer'],
            'payments.*.amount' => ['required', 'integer', 'min:1'],
            'note' => ['nullable', 'string', 'max:1000'],
            'sale_type' => ['nullable', 'string', 'in:retail,wholesale'],
            'items' => ['required', 'array', 'min:1'],
            'items.*.product_id' => ['required', 'exists:products,id'],
            'items.*.unit_id' => ['nullable', 'exists:units,id'],
            'items.*.quantity' => ['required', 'integer', 'min:1'],
            'items.*.unit_price' => ['nullable', 'integer', 'min:0'],
            'items.*.discount_amount' => ['nullable', 'integer', 'min:0'],
        ]);
    }
}
