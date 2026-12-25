<?php

namespace Database\Seeders;

use App\Models\Brand;
use App\Models\Category;
use App\Models\Customer;
use App\Models\CustomerCreditLedger;
use App\Models\Payment;
use App\Models\Product;
use App\Models\ProductUnit;
use App\Models\Sale;
use App\Models\SaleItem;
use App\Models\Setting;
use App\Models\StockMovement;
use App\Models\Unit;
use App\Models\User;
use Illuminate\Database\Seeder;
use Illuminate\Support\Facades\DB;

class DemoDataSeeder extends Seeder
{
    public function run(): void
    {
        $admin = User::query()->where('email', 'admin@minimart.local')->first();
        $adminId = $admin?->id;

        foreach ([
            'shop_name' => 'မီနီမတ်',
            'currency' => 'MMK',
            'phone' => '09-123-456-789',
            'address' => 'ရန်ကုန်မြို့၊ မြန်မာနိုင်ငံ',
            'allow_negative_stock' => '0',
            'tax_rate' => '0',
            'receipt_footer' => 'ကျေးဇူးတင်ပါသည် · ပြန်လာမည်ဟု မျှော်လင့်ပါသည်',
        ] as $key => $value) {
            Setting::set($key, $value);
        }

        foreach (['beverages' => 'အချိုရည်', 'snacks' => 'အဆာပြေ', 'groceries' => 'စားသောက်ကုန်', 'household' => 'အိမ်သုံးပစ္စည်း'] as $slug => $name) {
            Category::query()->updateOrCreate(['slug' => $slug], ['name' => $name, 'is_active' => true]);
        }
        $brand = Brand::query()->updateOrCreate(['slug' => 'generic'], ['name' => 'အမည်မသိ', 'is_active' => true]);

        $units = collect([
            'bottle' => 'ပုလင်း',
            'pack' => 'အထုပ်',
            'carton' => 'ကတ်',
            'sachet' => 'အိတ်',
            'piece' => 'အလုံး',
            'tray' => 'ဗန်း',
        ])->mapWithKeys(fn (string $name, string $key): array => [
            $key => Unit::query()->updateOrCreate(['name' => $name], ['base_value' => 1, 'is_active' => true]),
        ]);

        $productDefs = [
            ['key' => 'water', 'name' => 'ရေသောက် ၅၀၀ ml', 'barcode' => '885000000001', 'category' => 'beverages', 'base_unit' => 'bottle',
                'purchase_price' => 300, 'selling_price' => 500, 'wholesale_price' => 450, 'stock' => 360, 'min_stock' => 24,
                'units' => [
                    ['unit' => 'pack', 'conversion_factor' => 12, 'purchase_price' => 3600, 'selling_price' => 5500, 'wholesale_price' => 5000],
                    ['unit' => 'carton', 'conversion_factor' => 10, 'purchase_price' => 36000, 'selling_price' => 52000, 'wholesale_price' => 48000],
                ]],
            ['key' => 'cola', 'name' => 'ကိုကာကိုလာ ၃၃၀ ml', 'barcode' => '885000000002', 'category' => 'beverages', 'base_unit' => 'bottle',
                'purchase_price' => 500, 'selling_price' => 800, 'wholesale_price' => 700, 'stock' => 240, 'min_stock' => 24,
                'units' => [
                    ['unit' => 'pack', 'conversion_factor' => 6, 'purchase_price' => 3000, 'selling_price' => 4500, 'wholesale_price' => 4000],
                    ['unit' => 'carton', 'conversion_factor' => 4, 'purchase_price' => 12000, 'selling_price' => 17000, 'wholesale_price' => 15000],
                ]],
            ['key' => 'noodles', 'name' => 'ခေါက်ဆွဲခြောက်', 'barcode' => '885000000003', 'category' => 'groceries', 'base_unit' => 'pack',
                'purchase_price' => 600, 'selling_price' => 1000, 'wholesale_price' => 850, 'stock' => 120, 'min_stock' => 12,
                'units' => [
                    ['unit' => 'carton', 'conversion_factor' => 12, 'purchase_price' => 7200, 'selling_price' => 11000, 'wholesale_price' => 9500],
                ]],
            ['key' => 'chips', 'name' => 'အာလူးကြော်', 'barcode' => '885000000004', 'category' => 'snacks', 'base_unit' => 'sachet',
                'purchase_price' => 800, 'selling_price' => 1200, 'wholesale_price' => 1000, 'stock' => 60, 'min_stock' => 10,
                'units' => [
                    ['unit' => 'carton', 'conversion_factor' => 12, 'purchase_price' => 9600, 'selling_price' => 13500, 'wholesale_price' => 12000],
                ]],
            ['key' => 'oil', 'name' => 'မြေပဲဆီ ၁ လီတာ', 'barcode' => '885000000005', 'category' => 'groceries', 'base_unit' => 'bottle',
                'purchase_price' => 3200, 'selling_price' => 4000, 'wholesale_price' => 3700, 'stock' => 24, 'min_stock' => 6,
                'units' => [
                    ['unit' => 'carton', 'conversion_factor' => 12, 'purchase_price' => 38400, 'selling_price' => 46000, 'wholesale_price' => 43000],
                ]],
            ['key' => 'soap', 'name' => 'ပန်းကန်ဆေးဆပ်ပြာ', 'barcode' => '885000000006', 'category' => 'household', 'base_unit' => 'bottle',
                'purchase_price' => 1500, 'selling_price' => 2200, 'wholesale_price' => 1900, 'stock' => 48, 'min_stock' => 12,
                'units' => [
                    ['unit' => 'pack', 'conversion_factor' => 12, 'purchase_price' => 18000, 'selling_price' => 25000, 'wholesale_price' => 22000],
                ]],
            ['key' => 'eggs', 'name' => 'ကြက်ဥ', 'barcode' => '885000000007', 'category' => 'groceries', 'base_unit' => 'piece',
                'purchase_price' => 180, 'selling_price' => 250, 'wholesale_price' => 220, 'stock' => 100, 'min_stock' => 20,
                'units' => [
                    ['unit' => 'tray', 'conversion_factor' => 10, 'purchase_price' => 1800, 'selling_price' => 2400, 'wholesale_price' => 2100],
                ]],
            ['key' => 'coffee', 'name' => 'ကော်ဖီ ချက်ချင်း', 'barcode' => '885000000008', 'category' => 'beverages', 'base_unit' => 'sachet',
                'purchase_price' => 300, 'selling_price' => 500, 'wholesale_price' => 420, 'stock' => 80, 'min_stock' => 20,
                'units' => [
                    ['unit' => 'pack', 'conversion_factor' => 10, 'purchase_price' => 3000, 'selling_price' => 4600, 'wholesale_price' => 4000],
                ]],
        ];

        $products = [];
        foreach ($productDefs as $def) {
            $category = Category::query()->where('slug', $def['category'])->first();
            $product = Product::query()->firstOrCreate(['barcode' => $def['barcode']], [
                'name' => $def['name'],
                'category_id' => $category?->id,
                'brand_id' => $brand->id,
                'unit_id' => $units[$def['base_unit']]->id,
                'sku' => 'MM'.strtoupper(substr(md5($def['barcode']), 0, 8)),
                'purchase_price' => $def['purchase_price'],
                'selling_price' => $def['selling_price'],
                'wholesale_price' => $def['wholesale_price'],
                'stock' => $def['stock'],
                'min_stock' => $def['min_stock'],
                'is_active' => true,
            ]);

            if ($product->wasRecentlyCreated) {
                foreach ($def['units'] as $unitDef) {
                    ProductUnit::create([
                        'product_id' => $product->id,
                        'unit_id' => $units[$unitDef['unit']]->id,
                        'conversion_factor' => $unitDef['conversion_factor'],
                        'purchase_price' => $unitDef['purchase_price'],
                        'selling_price' => $unitDef['selling_price'],
                        'wholesale_price' => $unitDef['wholesale_price'],
                        'is_purchase_unit' => true,
                        'is_sale_unit' => true,
                    ]);
                }
                StockMovement::create([
                    'product_id' => $product->id,
                    'user_id' => $adminId,
                    'type' => 'opening',
                    'quantity' => $def['stock'],
                    'unit_cost' => $def['purchase_price'],
                    'note' => 'စတင်လက်ကျန်',
                ]);
            }

            $products[$def['key']] = $product->load('productUnits');
        }

        $customers = [];
        foreach ([
            'maung' => ['name' => 'မောင်မောင်', 'opening_balance' => 2500],
            'aye' => ['name' => 'အေးအေး', 'opening_balance' => 0],
            'soe' => ['name' => 'စိုးစိုး', 'opening_balance' => 1200],
            'tun' => ['name' => 'ထွန်းထွန်း', 'opening_balance' => 0],
        ] as $key => $def) {
            $customer = Customer::query()->firstOrCreate(['name' => $def['name']], [
                'outstanding_balance' => $def['opening_balance'],
                'credit_limit' => 0,
            ]);
            if ($customer->wasRecentlyCreated && $def['opening_balance'] > 0) {
                CustomerCreditLedger::create([
                    'customer_id' => $customer->id,
                    'user_id' => $adminId,
                    'type' => 'opening',
                    'amount' => $def['opening_balance'],
                    'balance_after' => $def['opening_balance'],
                    'note' => 'စတင်အကြွေးကျန်ငွေ',
                    'created_at' => now()->subDays(65)->setTime(9, 0),
                    'updated_at' => now()->subDays(65)->setTime(9, 0),
                ]);
            }
            $customers[$key] = $customer;
        }

        if (Sale::query()->where('invoice_no', 'like', 'DEMO-%')->exists()) {
            return;
        }

        DB::transaction(function () use ($products, $customers, $adminId, $units): void {
            $saleDefs = [
                ['invoice_no' => 'DEMO-0001', 'days_ago' => 58, 'customer' => null, 'method' => 'cash', 'paid' => null,
                    'lines' => [['water', 'bottle', 2], ['noodles', 'pack', 1]]],
                ['invoice_no' => 'DEMO-0002', 'days_ago' => 45, 'customer' => 'maung', 'method' => 'credit', 'paid' => 0,
                    'lines' => [['water', 'carton', 1], ['chips', 'sachet', 2]]],
                ['invoice_no' => 'DEMO-0003', 'days_ago' => 32, 'customer' => 'soe', 'method' => 'credit', 'paid' => 0,
                    'lines' => [['oil', 'bottle', 1], ['eggs', 'piece', 2], ['coffee', 'sachet', 3]]],
                ['invoice_no' => 'DEMO-0004', 'days_ago' => 14, 'customer' => 'aye', 'method' => 'cash', 'paid' => 10000,
                    'lines' => [['cola', 'pack', 2], ['soap', 'bottle', 2]]],
                ['invoice_no' => 'DEMO-0005', 'days_ago' => 3, 'customer' => 'tun', 'method' => 'card', 'paid' => null,
                    'lines' => [['noodles', 'carton', 1], ['water', 'bottle', 5]]],
                ['invoice_no' => 'DEMO-0006', 'days_ago' => 52, 'customer' => null, 'method' => 'cash', 'paid' => null,
                    'lines' => [['water', 'pack', 3], ['cola', 'pack', 2]]],
                ['invoice_no' => 'DEMO-0007', 'days_ago' => 40, 'customer' => null, 'method' => 'cash', 'paid' => null,
                    'lines' => [['noodles', 'carton', 1], ['chips', 'sachet', 3]]],
                ['invoice_no' => 'DEMO-0008', 'days_ago' => 28, 'customer' => null, 'method' => 'cash', 'paid' => null,
                    'lines' => [['oil', 'bottle', 1], ['eggs', 'tray', 1], ['coffee', 'pack', 2]]],
                ['invoice_no' => 'DEMO-0009', 'days_ago' => 21, 'customer' => null, 'method' => 'cash', 'paid' => null,
                    'lines' => [['water', 'carton', 1], ['soap', 'bottle', 3]]],
                ['invoice_no' => 'DEMO-0010', 'days_ago' => 10, 'customer' => null, 'method' => 'cash', 'paid' => null,
                    'lines' => [['cola', 'bottle', 3], ['eggs', 'tray', 1]]],
                ['invoice_no' => 'DEMO-0011', 'days_ago' => 6, 'customer' => null, 'method' => 'cash', 'paid' => null,
                    'lines' => [['noodles', 'pack', 2], ['oil', 'bottle', 1]]],
                ['invoice_no' => 'DEMO-0012', 'days_ago' => 1, 'customer' => null, 'method' => 'cash', 'paid' => null,
                    'lines' => [['water', 'bottle', 4], ['chips', 'carton', 1]]],
                ['invoice_no' => 'DEMO-0013', 'days_ago' => 0, 'customer' => null, 'method' => 'cash', 'paid' => null,
                    'lines' => [['cola', 'pack', 2], ['coffee', 'sachet', 5]]],
            ];

            foreach ($saleDefs as $def) {
                $timestamp = now()->subDays($def['days_ago'])->setTime(10, 30);
                $customer = $def['customer'] ? $customers[$def['customer']] : null;
                $subtotal = 0;
                $lines = [];

                foreach ($def['lines'] as [$productKey, $unitKey, $quantity]) {
                    $product = $products[$productKey];
                    $unitId = $units[$unitKey]->id;
                    $factors = $product->unitConversionFactors();
                    $isBase = $unitId === (int) $product->unit_id;
                    $productUnit = $product->productUnits->firstWhere('unit_id', $unitId);
                    $conversion = $isBase ? 1 : ($factors[$unitId] ?? 1);
                    $unitPrice = $isBase ? (int) $product->selling_price : (int) ($productUnit?->selling_price ?? $product->selling_price);
                    $unitCost = $isBase ? (int) $product->purchase_price : (int) ($productUnit?->purchase_price ?? $product->purchase_price * $conversion);
                    $baseQuantity = $quantity * $conversion;
                    $lineTotal = $unitPrice * $quantity;
                    $subtotal += $lineTotal;
                    $lines[] = [
                        'product' => $product,
                        'unit_id' => $unitId,
                        'quantity' => $quantity,
                        'base_quantity' => $baseQuantity,
                        'unit_price' => $unitPrice,
                        'cost_price' => $unitCost,
                        'line_total' => $lineTotal,
                    ];
                }

                $grandTotal = $subtotal;
                $paidAmount = $def['paid'] ?? ($def['method'] === 'credit' ? 0 : $grandTotal);
                $appliedPayment = min($paidAmount, $grandTotal);
                $dueAmount = max(0, $grandTotal - $appliedPayment);

                $sale = Sale::create([
                    'invoice_no' => $def['invoice_no'],
                    'customer_id' => $customer?->id,
                    'user_id' => $adminId,
                    'status' => 'completed',
                    'subtotal' => $subtotal,
                    'discount_amount' => 0,
                    'tax_amount' => 0,
                    'grand_total' => $grandTotal,
                    'paid_amount' => $appliedPayment,
                    'due_amount' => $dueAmount,
                    'change_amount' => 0,
                    'payment_status' => $dueAmount > 0 ? 'due' : 'paid',
                    'created_at' => $timestamp,
                    'updated_at' => $timestamp,
                ]);

                foreach ($lines as $line) {
                    SaleItem::create([
                        'sale_id' => $sale->id,
                        'product_id' => $line['product']->id,
                        'unit_id' => $line['unit_id'],
                        'quantity' => $line['quantity'],
                        'unit_price' => $line['unit_price'],
                        'cost_price' => $line['cost_price'],
                        'discount_amount' => 0,
                        'line_total' => $line['line_total'],
                        'created_at' => $timestamp,
                        'updated_at' => $timestamp,
                    ]);
                    Product::query()->whereKey($line['product']->id)->decrement('stock', $line['base_quantity']);
                    StockMovement::create([
                        'product_id' => $line['product']->id,
                        'user_id' => $adminId,
                        'type' => 'sale',
                        'quantity' => -$line['base_quantity'],
                        'unit_cost' => $line['cost_price'],
                        'reference_type' => Sale::class,
                        'reference_id' => $sale->id,
                        'note' => $sale->invoice_no,
                        'created_at' => $timestamp,
                        'updated_at' => $timestamp,
                    ]);
                }

                if ($appliedPayment > 0) {
                    Payment::create([
                        'sale_id' => $sale->id,
                        'customer_id' => $sale->customer_id,
                        'user_id' => $adminId,
                        'amount' => $appliedPayment,
                        'method' => $def['method'] === 'credit' ? 'cash' : $def['method'],
                        'type' => 'sale',
                        'reference' => $sale->invoice_no,
                        'created_at' => $timestamp,
                        'updated_at' => $timestamp,
                    ]);
                }

                if ($dueAmount > 0 && $customer) {
                    $customer->increment('outstanding_balance', $dueAmount);
                    $customer->refresh();
                    CustomerCreditLedger::create([
                        'customer_id' => $customer->id,
                        'user_id' => $adminId,
                        'type' => 'sale',
                        'amount' => $dueAmount,
                        'balance_after' => (int) $customer->outstanding_balance,
                        'reference_type' => Sale::class,
                        'reference_id' => $sale->id,
                        'note' => $sale->invoice_no,
                        'created_at' => $timestamp,
                        'updated_at' => $timestamp,
                    ]);
                }
            }

            foreach ([
                ['customer' => 'maung', 'days_ago' => 40, 'amount' => 20000, 'method' => 'cash'],
                ['customer' => 'soe', 'days_ago' => 30, 'amount' => 7200, 'method' => 'transfer'],
                ['customer' => 'aye', 'days_ago' => 12, 'amount' => 3400, 'method' => 'cash'],
            ] as $def) {
                $timestamp = now()->subDays($def['days_ago'])->setTime(14, 0);
                $customer = $customers[$def['customer']];
                $remaining = $def['amount'];
                $payments = [];
                $dueSales = Sale::query()
                    ->where('customer_id', $customer->id)
                    ->where('payment_status', 'due')
                    ->where('due_amount', '>', 0)
                    ->orderBy('id')
                    ->get();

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
                        'customer_id' => $customer->id,
                        'user_id' => $adminId,
                        'amount' => $apply,
                        'method' => $def['method'],
                        'type' => 'repayment',
                        'note' => 'အကြွေးဆပ်ငွေ '.$sale->invoice_no,
                        'created_at' => $timestamp,
                        'updated_at' => $timestamp,
                    ]);
                    $remaining -= $apply;
                }

                if ($remaining > 0) {
                    $payments[] = Payment::create([
                        'customer_id' => $customer->id,
                        'user_id' => $adminId,
                        'amount' => $remaining,
                        'method' => $def['method'],
                        'type' => 'repayment',
                        'note' => 'အကြွေးဆပ်ငွေ',
                        'created_at' => $timestamp,
                        'updated_at' => $timestamp,
                    ]);
                }

                $customer->decrement('outstanding_balance', $def['amount']);
                $customer->refresh();
                CustomerCreditLedger::create([
                    'customer_id' => $customer->id,
                    'user_id' => $adminId,
                    'type' => 'repayment',
                    'amount' => -$def['amount'],
                    'balance_after' => (int) $customer->outstanding_balance,
                    'reference_type' => Payment::class,
                    'reference_id' => $payments[0]->id,
                    'note' => 'အကြွေးဆပ်ငွေ',
                    'created_at' => $timestamp,
                    'updated_at' => $timestamp,
                ]);
            }
        });
    }
}
