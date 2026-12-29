<?php

namespace Tests\Feature;

use App\Models\Customer;
use App\Models\Payment;
use App\Models\Product;
use App\Models\ProductUnit;
use App\Models\Sale;
use App\Models\StockMovement;
use App\Models\Unit;
use App\Models\User;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

class PosBusinessRulesTest extends TestCase
{
    use RefreshDatabase;

    public function test_sale_converts_secondary_unit_to_base_stock_and_cost(): void
    {
        $user = User::factory()->create();
        $base = Unit::create(['name' => 'ပုလင်း', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $carton = Unit::create(['name' => 'ကတ်တွန်း', 'base_value' => 12, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $product = Product::create([
            'unit_id' => $base->id,
            'name' => 'ကိုကာကိုလာ',
            'sku' => 'MM00000011',
            'purchase_price' => 100,
            'selling_price' => 150,
            'stock' => 24,
            'min_stock' => 2,
            'is_active' => true,
            'created_by' => $user->id,
            'updated_by' => $user->id,
        ]);
        ProductUnit::create([
            'product_id' => $product->id,
            'unit_id' => $carton->id,
            'conversion_factor' => 12,
            'selling_price' => 1600,
            'purchase_price' => 1200,
            'created_by' => $user->id,
            'updated_by' => $user->id,
        ]);

        $response = $this->actingAs($user)->postJson('/api/v1/sales', [
            'payment_method' => 'cash',
            'items' => [['product_id' => $product->id, 'unit_id' => $carton->id, 'quantity' => 2]],
        ])->assertCreated()
            ->assertJsonPath('grand_total', 3200)
            ->assertJsonPath('items.0.unit_id', $carton->id)
            ->assertJsonPath('items.0.cost_price', '1200');

        $saleId = $response->json('id');
        $this->assertDatabaseHas('products', ['id' => $product->id, 'stock' => 0]);
        $this->assertDatabaseHas('stock_movements', [
            'product_id' => $product->id,
            'type' => 'sale',
            'quantity' => -24,
            'reference_id' => $saleId,
        ]);
        $this->assertDatabaseHas('sale_items', [
            'sale_id' => $saleId,
            'quantity' => 2,
            'line_total' => 3200,
        ]);
    }

    public function test_second_line_exceeding_total_stock_rolls_back_entire_sale(): void
    {
        $user = User::factory()->create();
        $unit = Unit::create(['name' => 'ပုလင်း', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $a = Product::create([
            'unit_id' => $unit->id, 'name' => 'A', 'sku' => 'MM00000012',
            'purchase_price' => 100, 'selling_price' => 200, 'stock' => 5, 'min_stock' => 1,
            'is_active' => true, 'created_by' => $user->id, 'updated_by' => $user->id,
        ]);
        $b = Product::create([
            'unit_id' => $unit->id, 'name' => 'B', 'sku' => 'MM00000013',
            'purchase_price' => 100, 'selling_price' => 200, 'stock' => 2, 'min_stock' => 1,
            'is_active' => true, 'created_by' => $user->id, 'updated_by' => $user->id,
        ]);

        $this->actingAs($user)->postJson('/api/v1/sales', [
            'payment_method' => 'cash',
            'items' => [
                ['product_id' => $a->id, 'quantity' => 3],
                ['product_id' => $b->id, 'quantity' => 3],
                ['product_id' => $a->id, 'quantity' => 3],
            ],
        ])->assertUnprocessable();

        $this->assertDatabaseHas('products', ['id' => $a->id, 'stock' => 5]);
        $this->assertDatabaseHas('products', ['id' => $b->id, 'stock' => 2]);
        $this->assertDatabaseCount('sales', 0);
        $this->assertDatabaseCount('sale_items', 0);
        $this->assertDatabaseCount('payments', 0);
        $this->assertDatabaseCount('stock_movements', 0);
    }

    public function test_credit_limit_is_enforced_and_no_partial_data_is_saved(): void
    {
        $user = User::factory()->create();
        $unit = Unit::create(['name' => 'ပုလင်း', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $product = Product::create([
            'unit_id' => $unit->id, 'name' => 'A', 'sku' => 'MM00000014',
            'purchase_price' => 100, 'selling_price' => 200, 'stock' => 10, 'min_stock' => 1,
            'is_active' => true, 'created_by' => $user->id, 'updated_by' => $user->id,
        ]);
        $customer = Customer::create(['name' => 'မောင်မောင်', 'credit_limit' => 500]);

        $this->actingAs($user)->postJson('/api/v1/sales', [
            'customer_id' => $customer->id,
            'payment_method' => 'credit',
            'items' => [['product_id' => $product->id, 'quantity' => 4]],
        ])->assertUnprocessable()->assertJsonValidationErrors(['customer_id']);

        $this->assertDatabaseHas('products', ['id' => $product->id, 'stock' => 10]);
        $this->assertDatabaseHas('customers', ['id' => $customer->id, 'outstanding_balance' => 0]);
        $this->assertDatabaseCount('sales', 0);
        $this->assertDatabaseCount('customer_credit_ledgers', 0);
    }

    public function test_voiding_credit_sale_restores_stock_and_outstanding_balance(): void
    {
        $user = User::factory()->create();
        $unit = Unit::create(['name' => 'ပုလင်း', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $product = Product::create([
            'unit_id' => $unit->id, 'name' => 'A', 'sku' => 'MM00000015',
            'purchase_price' => 100, 'selling_price' => 200, 'stock' => 10, 'min_stock' => 1,
            'is_active' => true, 'created_by' => $user->id, 'updated_by' => $user->id,
        ]);
        $customer = Customer::create(['name' => 'မောင်မောင်', 'credit_limit' => 5000]);

        $saleId = $this->actingAs($user)->postJson('/api/v1/sales', [
            'customer_id' => $customer->id,
            'payment_method' => 'credit',
            'items' => [['product_id' => $product->id, 'quantity' => 3]],
        ])->assertCreated()->json('id');

        $this->assertDatabaseHas('products', ['id' => $product->id, 'stock' => 7]);
        $this->assertDatabaseHas('customers', ['id' => $customer->id, 'outstanding_balance' => 600]);

        $this->actingAs($user)->deleteJson("/api/v1/sales/{$saleId}")->assertOk();

        $this->assertDatabaseHas('products', ['id' => $product->id, 'stock' => 10]);
        $this->assertDatabaseHas('customers', ['id' => $customer->id, 'outstanding_balance' => 0]);
        $this->assertDatabaseHas('stock_movements', ['reference_id' => $saleId, 'type' => 'return', 'quantity' => 3]);
        $this->assertDatabaseHas('customer_credit_ledgers', ['reference_id' => $saleId, 'type' => 'void', 'amount' => -600]);
        $this->assertDatabaseCount('payments', 0);
        $this->assertSame(0, Sale::query()->count());
        $this->assertSame(0, Payment::query()->count());
        $this->assertSame(1, StockMovement::query()->where('type', 'sale')->count());
        $this->assertSame(1, StockMovement::query()->where('type', 'return')->count());
    }
}
