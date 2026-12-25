<?php

namespace Tests\Feature;

use App\Models\Brand;
use App\Models\Category;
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
}
