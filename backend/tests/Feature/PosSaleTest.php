<?php

namespace Tests\Feature;

use App\Models\Brand;
use App\Models\Category;
use App\Models\Customer;
use App\Models\Payment;
use App\Models\Product;
use App\Models\Unit;
use App\Models\User;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

class PosSaleTest extends TestCase
{
    use RefreshDatabase;

    public function test_pos_sale_deducts_stock_and_records_payment(): void
    {
        $user = User::factory()->create();
        $category = Category::create(['name' => 'အချိုရည်', 'slug' => 'beverages', 'created_by' => $user->id, 'updated_by' => $user->id]);
        $brand = Brand::create(['name' => 'အမည်မသိ', 'slug' => 'unknown', 'created_by' => $user->id, 'updated_by' => $user->id]);
        $unit = Unit::create(['name' => 'ပုလင်း', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $product = Product::create([
            'category_id' => $category->id,
            'brand_id' => $brand->id,
            'unit_id' => $unit->id,
            'name' => 'ကိုကာကိုလာ',
            'sku' => 'MM00000001',
            'purchase_price' => 300,
            'selling_price' => 500,
            'stock' => 10,
            'min_stock' => 2,
            'is_active' => true,
            'created_by' => $user->id,
            'updated_by' => $user->id,
        ]);

        $response = $this->actingAs($user)->postJson('/api/v1/sales', [
            'payment_method' => 'cash',
            'paid_amount' => 1000,
            'items' => [
                ['product_id' => $product->id, 'quantity' => 2],
            ],
        ]);

        $response->assertCreated()
            ->assertJsonPath('grand_total', 1000)
            ->assertJsonPath('paid_amount', 1000)
            ->assertJsonPath('due_amount', 0)
            ->assertJsonPath('payment_status', 'paid')
            ->assertJsonPath('created_by', $user->id);

        $this->assertDatabaseHas('products', ['id' => $product->id, 'stock' => 8]);
        $this->assertDatabaseHas('stock_movements', [
            'product_id' => $product->id,
            'type' => 'sale',
            'quantity' => -2,
            'reference_id' => $response->json('id'),
        ]);
        $this->assertDatabaseHas('payments', ['sale_id' => $response->json('id'), 'amount' => 1000, 'method' => 'cash']);
    }

    public function test_pos_sale_rejects_insufficient_stock(): void
    {
        $user = User::factory()->create();
        $unit = Unit::create(['name' => 'ပုလင်း', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $product = Product::create([
            'unit_id' => $unit->id,
            'name' => 'ရေ',
            'sku' => 'MM00000002',
            'purchase_price' => 100,
            'selling_price' => 200,
            'stock' => 1,
            'min_stock' => 1,
            'is_active' => true,
            'created_by' => $user->id,
            'updated_by' => $user->id,
        ]);

        $this->actingAs($user)->postJson('/api/v1/sales', [
            'items' => [['product_id' => $product->id, 'quantity' => 3]],
        ])->assertUnprocessable();

        $this->assertDatabaseHas('products', ['id' => $product->id, 'stock' => 1]);
        $this->assertDatabaseCount('sales', 0);
        $this->assertDatabaseCount('payments', 0);
        $this->assertDatabaseCount('stock_movements', 0);
    }

    public function test_pos_sale_records_split_payments_and_ignores_tax(): void
    {
        $user = User::factory()->create();
        $unit = Unit::create(['name' => 'ပုလင်း', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $product = Product::create([
            'unit_id' => $unit->id,
            'name' => 'ကိုကာကိုလာ',
            'sku' => 'MM00000003',
            'purchase_price' => 300,
            'selling_price' => 500,
            'stock' => 10,
            'min_stock' => 2,
            'is_active' => true,
            'created_by' => $user->id,
            'updated_by' => $user->id,
        ]);

        $response = $this->actingAs($user)->postJson('/api/v1/sales', [
            'tax_amount' => 100,
            'payments' => [
                ['method' => 'cash', 'amount' => 1200],
                ['method' => 'card', 'amount' => 800],
            ],
            'items' => [
                ['product_id' => $product->id, 'quantity' => 4],
            ],
        ]);

        $response->assertCreated()
            ->assertJsonPath('grand_total', 2000)
            ->assertJsonPath('paid_amount', 2000)
            ->assertJsonPath('due_amount', 0)
            ->assertJsonPath('change_amount', 0)
            ->assertJsonPath('payment_status', 'paid');

        $this->assertDatabaseCount('payments', 2);
        $this->assertDatabaseHas('payments', ['sale_id' => $response->json('id'), 'method' => 'cash', 'amount' => 1200, 'type' => 'sale']);
        $this->assertDatabaseHas('payments', ['sale_id' => $response->json('id'), 'method' => 'card', 'amount' => 800, 'type' => 'sale']);
    }

    public function test_pos_split_payments_allow_overpayment_and_record_change(): void
    {
        $user = User::factory()->create();
        $unit = Unit::create(['name' => 'ပုလင်း', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $product = Product::create([
            'unit_id' => $unit->id,
            'name' => 'ကိုကာကိုလာ',
            'sku' => 'MM00000004',
            'purchase_price' => 300,
            'selling_price' => 500,
            'stock' => 10,
            'min_stock' => 2,
            'is_active' => true,
            'created_by' => $user->id,
            'updated_by' => $user->id,
        ]);

        $response = $this->actingAs($user)->postJson('/api/v1/sales', [
            'payments' => [
                ['method' => 'cash', 'amount' => 1200],
                ['method' => 'card', 'amount' => 900],
            ],
            'items' => [
                ['product_id' => $product->id, 'quantity' => 4],
            ],
        ])->assertCreated()
            ->assertJsonPath('grand_total', 2000)
            ->assertJsonPath('paid_amount', 2100)
            ->assertJsonPath('due_amount', 0)
            ->assertJsonPath('change_amount', 100)
            ->assertJsonPath('payment_status', 'paid');

        $this->assertSame(2000, (int) Payment::query()->where('sale_id', $response->json('id'))->sum('amount'));
        $this->assertDatabaseHas('payments', ['sale_id' => $response->json('id'), 'method' => 'cash', 'amount' => 1200, 'type' => 'sale']);
        $this->assertDatabaseHas('payments', ['sale_id' => $response->json('id'), 'method' => 'card', 'amount' => 800, 'type' => 'sale']);
    }

    public function test_pos_single_payment_overpay_records_tendered_amount_and_change(): void
    {
        $user = User::factory()->create();
        $category = Category::create(['name' => 'အခြားအခို', 'slug' => 'other-drinks', 'created_by' => $user->id, 'updated_by' => $user->id]);
        $brand = Brand::create(['name' => 'အခြားအမှတ်တံဆိပ်', 'slug' => 'other-brand', 'created_by' => $user->id, 'updated_by' => $user->id]);
        $unit = Unit::create(['name' => 'ခု', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $product = Product::create([
            'category_id' => $category->id,
            'brand_id' => $brand->id,
            'unit_id' => $unit->id,
            'name' => 'မန်ကျည်းသီးနှပ်',
            'sku' => 'SKU-OVER-1',
            'selling_price' => 500,
            'purchase_price' => 300,
            'stock' => 10,
            'is_active' => true,
            'created_by' => $user->id,
            'updated_by' => $user->id,
        ]);

        $response = $this->actingAs($user)->postJson('/api/v1/sales', [
            'payment_method' => 'cash',
            'paid_amount' => 1000,
            'items' => [['product_id' => $product->id, 'quantity' => 1]],
        ])->assertCreated()
            ->assertJsonPath('grand_total', 500)
            ->assertJsonPath('paid_amount', 1000)
            ->assertJsonPath('change_amount', 500)
            ->assertJsonPath('due_amount', 0)
            ->assertJsonPath('payment_status', 'paid');

        $this->assertSame(500, (int) Payment::query()->where('sale_id', $response->json('id'))->sum('amount'));
    }

    public function test_pos_split_payments_can_leave_credit_due_for_customer(): void
    {
        $user = User::factory()->create();
        $unit = Unit::create(['name' => 'ပုလင်း', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $product = Product::create([
            'unit_id' => $unit->id,
            'name' => 'ကိုကာကိုလာ',
            'sku' => 'MM00000005',
            'purchase_price' => 300,
            'selling_price' => 500,
            'stock' => 10,
            'min_stock' => 2,
            'is_active' => true,
            'created_by' => $user->id,
            'updated_by' => $user->id,
        ]);
        $customer = Customer::create(['name' => 'မောင်မောင်', 'credit_limit' => 1000]);

        $response = $this->actingAs($user)->postJson('/api/v1/sales', [
            'customer_id' => $customer->id,
            'payments' => [
                ['method' => 'cash', 'amount' => 1000],
                ['method' => 'transfer', 'amount' => 500],
            ],
            'items' => [
                ['product_id' => $product->id, 'quantity' => 4],
            ],
        ])->assertCreated()
            ->assertJsonPath('paid_amount', 1500)
            ->assertJsonPath('due_amount', 500)
            ->assertJsonPath('payment_status', 'due');

        $this->assertDatabaseHas('customers', ['id' => $customer->id, 'outstanding_balance' => 500]);
        $this->assertDatabaseHas('customer_credit_ledgers', [
            'customer_id' => $customer->id,
            'type' => 'sale',
            'amount' => 500,
            'reference_id' => $response->json('id'),
        ]);
        $this->assertDatabaseHas('payments', ['sale_id' => $response->json('id'), 'method' => 'transfer', 'amount' => 500]);
    }
}
