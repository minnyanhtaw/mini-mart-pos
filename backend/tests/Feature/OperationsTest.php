<?php

namespace Tests\Feature;

use App\Models\Product;
use App\Models\Unit;
use App\Models\User;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

class OperationsTest extends TestCase
{
    use RefreshDatabase;

    public function test_inventory_adjustment_and_reports_work_end_to_end(): void
    {
        $user = User::factory()->create();
        $unit = Unit::create(['name' => 'ပုလင်း', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $product = Product::create([
            'unit_id' => $unit->id,
            'name' => 'သောက်ရေ',
            'sku' => 'MM00000003',
            'purchase_price' => 300,
            'selling_price' => 500,
            'stock' => 10,
            'min_stock' => 2,
            'is_active' => true,
            'created_by' => $user->id,
            'updated_by' => $user->id,
        ]);

        $this->actingAs($user)->postJson('/api/v1/inventory/adjustments', [
            'product_id' => $product->id,
            'type' => 'in',
            'quantity' => 5,
        ])->assertCreated()->assertJsonPath('quantity', 5);
        $this->assertDatabaseHas('products', ['id' => $product->id, 'stock' => 15]);

        $this->actingAs($user)->postJson('/api/v1/sales', [
            'payment_method' => 'cash',
            'paid_amount' => 1000,
            'items' => [['product_id' => $product->id, 'quantity' => 2]],
        ])->assertCreated()->assertJsonPath('grand_total', 1000);

        $this->assertDatabaseHas('products', ['id' => $product->id, 'stock' => 13]);

        $this->actingAs($user)->getJson('/api/v1/reports/summary')
            ->assertOk()
            ->assertJsonPath('sales_total', 1000)
            ->assertJsonPath('cogs', '600')
            ->assertJsonPath('gross_profit', '400')
            ->assertJsonMissingPath('expenses_total')
            ->assertJsonPath('sale_count', 1);
    }
}
