<?php

namespace Tests\Feature;

use App\Models\Product;
use App\Models\Unit;
use App\Models\User;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

class ProductUnitsTest extends TestCase
{
    use RefreshDatabase;

    public function test_product_can_have_multiple_units(): void
    {
        $user = User::factory()->create();
        $bottle = Unit::create(['name' => 'ပုလင်း', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $pack = Unit::create(['name' => 'အထုပ်', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);

        $response = $this->actingAs($user)->postJson('/api/v1/products', [
            'unit_id' => $bottle->id,
            'name' => 'သောက်ရေ',
            'purchase_price' => 100,
            'selling_price' => 200,
            'stock' => 24,
            'is_active' => true,
            'product_units' => [
                ['unit_id' => $pack->id, 'conversion_factor' => 12, 'purchase_price' => 1100, 'selling_price' => 2000],
            ],
        ]);

        $response->assertCreated()
            ->assertJsonCount(1, 'product_units')
            ->assertJsonPath('product_units.0.unit_id', $pack->id)
            ->assertJsonPath('product_units.0.conversion_factor', 12)
            ->assertJsonPath('product_units.0.purchase_price', '1100');

        $this->assertDatabaseHas('product_units', [
            'product_id' => $response->json('id'),
            'unit_id' => $pack->id,
            'conversion_factor' => 12,
            'purchase_price' => 1100,
            'selling_price' => 2000,
        ]);
    }

    public function test_selling_in_secondary_unit_deducts_base_stock_by_conversion(): void
    {
        $user = User::factory()->create();
        $bottle = Unit::create(['name' => 'ပုလင်း', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $pack = Unit::create(['name' => 'အထုပ်', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $product = Product::create([
            'unit_id' => $bottle->id,
            'name' => 'သောက်ရေ',
            'sku' => 'MMUNIT001',
            'purchase_price' => 100,
            'selling_price' => 200,
            'stock' => 24,
            'is_active' => true,
            'created_by' => $user->id,
            'updated_by' => $user->id,
        ]);
        $product->productUnits()->create([
            'unit_id' => $pack->id,
            'conversion_factor' => 12,
            'selling_price' => 2000,
            'is_sale_unit' => true,
        ]);

        $sale = $this->actingAs($user)->postJson('/api/v1/sales', [
            'payment_method' => 'cash',
            'items' => [
                ['product_id' => $product->id, 'unit_id' => $pack->id, 'quantity' => 1],
            ],
        ]);

        $sale->assertCreated()->assertJsonPath('grand_total', 2000);
        $this->assertDatabaseHas('products', ['id' => $product->id, 'stock' => 12]);
        $this->assertDatabaseHas('sale_items', [
            'sale_id' => $sale->json('id'),
            'unit_id' => $pack->id,
            'quantity' => 1,
            'unit_price' => 2000,
            'cost_price' => 1200,
        ]);
        $this->assertDatabaseHas('stock_movements', [
            'product_id' => $product->id,
            'type' => 'sale',
            'quantity' => -12,
        ]);

        $this->actingAs($user)->deleteJson('/api/v1/sales/'.$sale->json('id'))->assertOk();
        $this->assertDatabaseHas('products', ['id' => $product->id, 'stock' => 24]);
    }

    public function test_barcode_per_unit_resolves_the_matching_unit(): void
    {
        $user = User::factory()->create();
        $bottle = Unit::create(['name' => 'ပုလင်း', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $pack = Unit::create(['name' => 'အထုပ်', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);

        $created = $this->actingAs($user)->postJson('/api/v1/products', [
            'unit_id' => $bottle->id,
            'name' => 'သောက်ရေ',
            'barcode' => 'BOTTLE-001',
            'purchase_price' => 100,
            'selling_price' => 200,
            'stock' => 24,
            'is_active' => true,
            'product_units' => [
                ['unit_id' => $pack->id, 'conversion_factor' => 12, 'selling_price' => 2000, 'barcode' => 'PACK-001'],
            ],
        ]);
        $created->assertCreated();
        $this->assertDatabaseHas('product_barcodes', ['barcode' => 'PACK-001', 'unit_id' => $pack->id]);

        $this->actingAs($user)->getJson('/api/v1/products-barcode/PACK-001')
            ->assertOk()
            ->assertJsonPath('matched_unit.unit_id', $pack->id)
            ->assertJsonPath('matched_unit.selling_price', 2000)
            ->assertJsonPath('matched_unit.conversion', 12);

        $this->actingAs($user)->getJson('/api/v1/products-barcode/BOTTLE-001')
            ->assertOk()
            ->assertJsonPath('matched_unit.unit_id', $bottle->id)
            ->assertJsonPath('matched_unit.selling_price', 200)
            ->assertJsonPath('matched_unit.conversion', 1);
    }

    public function test_units_are_created_only_when_saving_a_product(): void
    {
        $user = User::factory()->create();

        $created = $this->actingAs($user)->postJson('/api/v1/products', [
            'unit_id' => 'new:ပုလင်း',
            'name' => 'သောက်ရေ',
            'purchase_price' => 100,
            'selling_price' => 200,
            'stock' => 12,
            'is_active' => true,
            'product_units' => [
                ['unit_id' => 'new:အထုပ်', 'conversion_factor' => 12, 'selling_price' => 2000],
            ],
        ]);

        $created->assertCreated()
            ->assertJsonPath('unit.name', 'ပုလင်း')
            ->assertJsonPath('product_units.0.unit.name', 'အထုပ်');
        $this->assertDatabaseHas('units', ['name' => 'ပုလင်း']);
        $this->assertDatabaseHas('units', ['name' => 'အထုပ်']);
    }

    public function test_restock_can_use_secondary_unit(): void
    {
        $user = User::factory()->create();
        $bottle = Unit::create(['name' => 'ပုလင်း', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $pack = Unit::create(['name' => 'အထုပ်', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $product = Product::create([
            'unit_id' => $bottle->id,
            'name' => 'သောက်ရေ',
            'purchase_price' => 100,
            'selling_price' => 200,
            'stock' => 0,
            'is_active' => true,
            'created_by' => $user->id,
            'updated_by' => $user->id,
        ]);
        $product->productUnits()->create([
            'unit_id' => $pack->id,
            'conversion_factor' => 12,
            'selling_price' => 2000,
            'is_sale_unit' => true,
        ]);

        $this->actingAs($user)->postJson('/api/v1/inventory/adjustments', [
            'product_id' => $product->id,
            'unit_id' => $pack->id,
            'type' => 'in',
            'quantity' => 2,
            'unit_cost' => 1200,
        ])->assertCreated()->assertJsonPath('quantity', 24);

        $this->assertDatabaseHas('products', ['id' => $product->id, 'stock' => 24]);
        $this->assertDatabaseHas('stock_movements', [
            'product_id' => $product->id,
            'type' => 'in',
            'quantity' => 24,
            'unit_cost' => 100,
        ]);
    }

    public function test_combined_lines_for_same_product_cannot_oversell_stock(): void
    {
        $user = User::factory()->create();
        $bottle = Unit::create(['name' => 'ပုလင်း', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $pack = Unit::create(['name' => 'အထုပ်', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $product = Product::create([
            'unit_id' => $bottle->id,
            'name' => 'သောက်ရေ',
            'purchase_price' => 100,
            'selling_price' => 200,
            'stock' => 24,
            'is_active' => true,
            'created_by' => $user->id,
            'updated_by' => $user->id,
        ]);
        $product->productUnits()->create([
            'unit_id' => $pack->id,
            'conversion_factor' => 12,
            'selling_price' => 2000,
            'is_sale_unit' => true,
        ]);

        $this->actingAs($user)->postJson('/api/v1/sales', [
            'payment_method' => 'cash',
            'items' => [
                ['product_id' => $product->id, 'unit_id' => $pack->id, 'quantity' => 1],
                ['product_id' => $product->id, 'unit_id' => $bottle->id, 'quantity' => 20],
            ],
        ])->assertStatus(422)->assertJsonValidationErrors('items');

        $this->assertDatabaseHas('products', ['id' => $product->id, 'stock' => 24]);
        $this->assertDatabaseCount('sales', 0);
    }

    public function test_selling_price_can_be_updated_after_restock(): void
    {
        $user = User::factory()->create();
        $unit = Unit::create(['name' => 'ပုလင်း', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $product = Product::create([
            'unit_id' => $unit->id,
            'name' => 'သောက်ရေ',
            'purchase_price' => 100,
            'selling_price' => 200,
            'stock' => 0,
            'is_active' => true,
            'created_by' => $user->id,
            'updated_by' => $user->id,
        ]);

        $this->actingAs($user)->patchJson('/api/v1/products/'.$product->id.'/selling-price', ['selling_price' => 250])
            ->assertOk()
            ->assertJsonPath('selling_price', 250);
        $this->assertDatabaseHas('products', ['id' => $product->id, 'selling_price' => 250]);
    }

    public function test_retail_and_wholesale_prices_can_be_updated_for_every_unit_after_restock(): void
    {
        $user = User::factory()->create();
        $bottle = Unit::create(['name' => 'ပုလင်း', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $pack = Unit::create(['name' => 'အထုပ်', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);

        $created = $this->actingAs($user)->postJson('/api/v1/products', [
            'unit_id' => $bottle->id,
            'name' => 'သောက်ရေ',
            'purchase_price' => 96,
            'selling_price' => 200,
            'wholesale_price' => 180,
            'product_units' => [
                ['unit_id' => $pack->id, 'conversion_factor' => 12, 'selling_price' => 2200, 'wholesale_price' => 2000],
            ],
        ])->assertCreated();

        $packRowId = $created->json('product_units.0.id');
        $this->assertDatabaseHas('product_units', ['id' => $packRowId, 'selling_price' => 2200, 'wholesale_price' => 2000]);

        $this->actingAs($user)->patchJson('/api/v1/products/'.$created->json('id').'/prices', [
            'selling_price' => 250,
            'wholesale_price' => 220,
            'product_units' => [
                ['id' => $packRowId, 'selling_price' => 2800, 'wholesale_price' => 2600],
            ],
        ])->assertOk()
            ->assertJsonPath('selling_price', 250)
            ->assertJsonPath('wholesale_price', 220)
            ->assertJsonPath('product_units.0.selling_price', 2800)
            ->assertJsonPath('product_units.0.wholesale_price', 2600);

        $this->assertDatabaseHas('products', ['id' => $created->json('id'), 'selling_price' => 250, 'wholesale_price' => 220]);
        $this->assertDatabaseHas('product_units', ['id' => $packRowId, 'selling_price' => 2800, 'wholesale_price' => 2600]);
    }

    public function test_unused_unit_can_be_deleted_but_assigned_unit_cannot(): void
    {
        $user = User::factory()->create();
        $used = Unit::create(['name' => 'ပုလင်း', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $unused = Unit::create(['name' => 'အကွက်', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        Product::create([
            'unit_id' => $used->id,
            'name' => 'သောက်ရေ',
            'purchase_price' => 100,
            'selling_price' => 200,
            'stock' => 0,
            'is_active' => true,
            'created_by' => $user->id,
            'updated_by' => $user->id,
        ]);

        $this->actingAs($user)->deleteJson('/api/v1/units/'.$used->id)
            ->assertStatus(422)->assertJsonValidationErrors('unit');
        $this->assertDatabaseHas('units', ['id' => $used->id]);

        $this->actingAs($user)->deleteJson('/api/v1/units/'.$unused->id)->assertOk();
        $this->assertDatabaseMissing('units', ['id' => $unused->id]);
    }

    public function test_restock_pack_cost_and_quantity_convert_to_base_with_opening_movement(): void
    {
        $user = User::factory()->create();
        $bottle = Unit::create(['name' => 'ပုလင်း', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $pack = Unit::create(['name' => 'အထုပ်', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);

        $created = $this->actingAs($user)->postJson('/api/v1/products', [
            'unit_id' => $bottle->id,
            'name' => 'သောက်ရေ',
            'purchase_price' => 96,
            'selling_price' => 200,
            'stock' => 0,
            'is_active' => true,
            'restock_unit_id' => $pack->id,
            'restock_cost' => 1150,
            'restock_quantity' => 3,
            'base_cost_overridden' => false,
            'product_units' => [
                ['unit_id' => $pack->id, 'conversion_factor' => 12, 'purchase_price' => 1150, 'selling_price' => 2000],
            ],
        ]);

        $created->assertCreated()
            ->assertJsonPath('purchase_price', '95.8333333333')
            ->assertJsonPath('stock', 36);
        $this->assertDatabaseHas('products', [
            'id' => $created->json('id'),
            'purchase_price' => '95.8333333333',
            'stock' => 36,
        ]);
        $this->assertDatabaseHas('stock_movements', [
            'product_id' => $created->json('id'),
            'unit_id' => $pack->id,
            'type' => 'opening',
            'quantity' => 36,
            'unit_cost' => '95.8333333333',
            'note' => 'Opening stock (3 အထုပ် × 12 = 36 ပုလင်း)',
        ]);
    }

    public function test_extra_unit_conversion_is_chained_from_previous_unit(): void
    {
        $user = User::factory()->create();
        $bottle = Unit::create(['name' => 'ပုလင်း', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $carton = Unit::create(['name' => 'ဖာကတ်', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $box = Unit::create(['name' => 'ကတ်', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);

        $created = $this->actingAs($user)->postJson('/api/v1/products', [
            'unit_id' => $bottle->id,
            'name' => 'သောက်ရေ',
            'purchase_price' => 0,
            'selling_price' => 100,
            'restock_unit_id' => $box->id,
            'restock_cost' => 6000,
            'restock_quantity' => 2,
            'product_units' => [
                ['unit_id' => $carton->id, 'conversion_factor' => 12, 'selling_price' => 1100, 'barcode' => 'CARTON-1'],
                ['unit_id' => $box->id, 'conversion_factor' => 10, 'selling_price' => 10500, 'barcode' => 'BOX-1'],
            ],
        ])->assertCreated()
            ->assertJsonPath('purchase_price', '50')
            ->assertJsonPath('stock', 240);

        $this->assertDatabaseHas('stock_movements', [
            'product_id' => $created->json('id'),
            'unit_id' => $box->id,
            'type' => 'opening',
            'quantity' => 240,
            'unit_cost' => 50,
            'note' => 'Opening stock (2 ကတ် × 120 = 240 ပုလင်း)',
        ]);

        $this->actingAs($user)->getJson('/api/v1/products-barcode/BOX-1')
            ->assertOk()
            ->assertJsonPath('matched_unit.unit_id', $box->id)
            ->assertJsonPath('matched_unit.conversion', 120);

        $this->actingAs($user)->postJson('/api/v1/inventory/adjustments', [
            'product_id' => $created->json('id'),
            'unit_id' => $box->id,
            'type' => 'out',
            'quantity' => 1,
        ])->assertCreated();
        $this->assertDatabaseHas('products', ['id' => $created->json('id'), 'stock' => 120]);

        $this->actingAs($user)->postJson('/api/v1/sales', [
            'payment_method' => 'cash',
            'paid_amount' => 10500,
            'items' => [['product_id' => $created->json('id'), 'unit_id' => $box->id, 'quantity' => 1]],
        ])->assertCreated()->assertJsonPath('grand_total', 10500);
        $this->assertDatabaseHas('products', ['id' => $created->json('id'), 'stock' => 0]);
    }

    public function test_manual_base_cost_override_is_preserved(): void
    {
        $user = User::factory()->create();
        $bottle = Unit::create(['name' => 'ပုလင်း', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $pack = Unit::create(['name' => 'အထုပ်', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);

        $created = $this->actingAs($user)->postJson('/api/v1/products', [
            'unit_id' => $bottle->id,
            'name' => 'သောက်ရေ',
            'purchase_price' => 90,
            'selling_price' => 200,
            'stock' => 0,
            'is_active' => true,
            'restock_unit_id' => $pack->id,
            'restock_cost' => 1150,
            'restock_quantity' => 2,
            'base_cost_overridden' => true,
            'product_units' => [
                ['unit_id' => $pack->id, 'conversion_factor' => 12, 'purchase_price' => 1150, 'selling_price' => 2000],
            ],
        ]);

        $created->assertCreated()
            ->assertJsonPath('purchase_price', '90')
            ->assertJsonPath('stock', 24);
        $this->assertDatabaseHas('stock_movements', [
            'product_id' => $created->json('id'),
            'quantity' => 24,
            'unit_cost' => 90,
        ]);
    }

    public function test_invalid_conversion_factor_is_rejected(): void
    {
        $user = User::factory()->create();
        $bottle = Unit::create(['name' => 'ပုလင်း', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $pack = Unit::create(['name' => 'အထုပ်', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);

        $this->actingAs($user)->postJson('/api/v1/products', [
            'unit_id' => $bottle->id,
            'name' => 'သောက်ရေ',
            'purchase_price' => 100,
            'selling_price' => 200,
            'is_active' => true,
            'product_units' => [
                ['unit_id' => $pack->id, 'conversion_factor' => 0, 'selling_price' => 2000],
            ],
        ])->assertStatus(422)->assertJsonValidationErrors('product_units.0.conversion_factor');
    }

    public function test_single_unit_product_uses_restock_unit_without_conversion(): void
    {
        $user = User::factory()->create();
        $bottle = Unit::create(['name' => 'ပုလင်း', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);

        $created = $this->actingAs($user)->postJson('/api/v1/products', [
            'unit_id' => $bottle->id,
            'name' => 'သောက်ရေ',
            'purchase_price' => 50,
            'selling_price' => 100,
            'stock' => 0,
            'is_active' => true,
            'restock_unit_id' => $bottle->id,
            'restock_cost' => 50,
            'restock_quantity' => 10,
        ]);

        $created->assertCreated()
            ->assertJsonPath('purchase_price', '50')
            ->assertJsonPath('stock', 10);
        $this->assertDatabaseHas('stock_movements', [
            'product_id' => $created->json('id'),
            'unit_id' => $bottle->id,
            'type' => 'opening',
            'quantity' => 10,
            'unit_cost' => 50,
        ]);
    }

    public function test_editing_product_does_not_change_stock_or_opening_movement(): void
    {
        $user = User::factory()->create();
        $bottle = Unit::create(['name' => 'ပုလင်း', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $pack = Unit::create(['name' => 'အထုပ်', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);

        $created = $this->actingAs($user)->postJson('/api/v1/products', [
            'unit_id' => $bottle->id,
            'name' => 'သောက်ရေ',
            'purchase_price' => 100,
            'selling_price' => 200,
            'restock_unit_id' => $pack->id,
            'restock_cost' => 1200,
            'restock_quantity' => 2,
            'is_active' => true,
            'product_units' => [
                ['unit_id' => $pack->id, 'conversion_factor' => 12, 'purchase_price' => 1200, 'selling_price' => 2000],
            ],
        ])->assertCreated();
        $productId = $created->json('id');

        $this->actingAs($user)->putJson('/api/v1/products/'.$productId, [
            'unit_id' => $bottle->id,
            'name' => 'သောက်ရေ အသစ်',
            'purchase_price' => 100,
            'selling_price' => 220,
            'stock' => 999,
            'restock_unit_id' => $pack->id,
            'restock_cost' => 1200,
            'restock_quantity' => 5,
            'is_active' => true,
            'product_units' => [
                ['unit_id' => $pack->id, 'conversion_factor' => 12, 'purchase_price' => 1200, 'selling_price' => 2200],
            ],
        ])->assertOk()->assertJsonPath('stock', 24);

        $this->assertDatabaseHas('products', ['id' => $productId, 'stock' => 24, 'name' => 'သောက်ရေ အသစ်']);
        $this->assertDatabaseCount('stock_movements', 1);
        $this->assertDatabaseHas('stock_movements', ['product_id' => $productId, 'type' => 'opening', 'quantity' => 24]);
    }

    public function test_barcode_can_be_shared_within_one_product_but_not_with_another_product(): void
    {
        $user = User::factory()->create();
        $bottle = Unit::create(['name' => 'ပုလင်း', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $pack = Unit::create(['name' => 'အထုပ်', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $box = Unit::create(['name' => 'ဖာ', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);

        $created = $this->actingAs($user)->postJson('/api/v1/products', [
            'unit_id' => $bottle->id,
            'name' => 'သောက်ရေ',
            'barcode' => 'SHARED-001',
            'purchase_price' => 100,
            'selling_price' => 200,
            'is_active' => true,
            'product_units' => [
                ['unit_id' => $pack->id, 'conversion_factor' => 12, 'selling_price' => 2000, 'barcode' => 'SHARED-001'],
                ['unit_id' => $box->id, 'conversion_factor' => 24, 'selling_price' => 3800, 'barcode' => 'SHARED-001'],
            ],
        ]);

        $created->assertCreated();
        $this->assertDatabaseCount('product_barcodes', 0);

        $this->actingAs($user)->getJson('/api/v1/products-barcode/SHARED-001')
            ->assertOk()
            ->assertJsonPath('matched_unit.unit_id', $bottle->id);

        $this->actingAs($user)->postJson('/api/v1/products', [
            'unit_id' => $bottle->id,
            'name' => 'အခြားပစ္စည်း',
            'barcode' => 'SHARED-001',
            'purchase_price' => 100,
            'selling_price' => 200,
            'is_active' => true,
        ])->assertStatus(422)->assertJsonValidationErrors('barcode');

        $this->actingAs($user)->postJson('/api/v1/products', [
            'unit_id' => $bottle->id,
            'name' => 'အခြားပစ္စည်း',
            'purchase_price' => 100,
            'selling_price' => 200,
            'is_active' => true,
            'product_units' => [
                ['unit_id' => $pack->id, 'conversion_factor' => 12, 'selling_price' => 2000, 'barcode' => 'SHARED-001'],
            ],
        ])->assertStatus(422)->assertJsonValidationErrors('barcode');
    }

    public function test_duplicate_barcodes_between_units_of_one_product_are_deduplicated(): void
    {
        $user = User::factory()->create();
        $bottle = Unit::create(['name' => 'ပုလင်း', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $pack = Unit::create(['name' => 'အထုပ်', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $box = Unit::create(['name' => 'ဖာ', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);

        $created = $this->actingAs($user)->postJson('/api/v1/products', [
            'unit_id' => $bottle->id,
            'name' => 'သောက်ရေ',
            'purchase_price' => 100,
            'selling_price' => 200,
            'is_active' => true,
            'product_units' => [
                ['unit_id' => $pack->id, 'conversion_factor' => 12, 'selling_price' => 2000, 'barcode' => 'UNIT-SHARED'],
                ['unit_id' => $box->id, 'conversion_factor' => 24, 'selling_price' => 3800, 'barcode' => 'UNIT-SHARED'],
            ],
        ]);

        $created->assertCreated();
        $this->assertDatabaseCount('product_barcodes', 1);
        $this->assertDatabaseHas('product_barcodes', ['product_id' => $created->json('id'), 'barcode' => 'UNIT-SHARED']);
        $this->actingAs($user)->getJson('/api/v1/products-barcode/UNIT-SHARED')->assertOk();
    }

    public function test_editing_extra_unit_preserves_positive_conversion_and_rejects_non_positive(): void
    {
        $user = User::factory()->create();
        $bottle = Unit::create(['name' => 'ပုလင်း', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $pack = Unit::create(['name' => 'အထုပ်', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $box = Unit::create(['name' => 'ဖာ', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $product = Product::create([
            'unit_id' => $bottle->id,
            'name' => 'ကော်ဖီ',
            'purchase_price' => 60,
            'selling_price' => 350,
            'stock' => 480,
            'is_active' => true,
            'created_by' => $user->id,
            'updated_by' => $user->id,
        ]);
        $product->productUnits()->create(['unit_id' => $pack->id, 'conversion_factor' => 10, 'selling_price' => 3300, 'is_sale_unit' => true]);
        $product->productUnits()->create(['unit_id' => $box->id, 'conversion_factor' => 1240, 'selling_price' => 76000, 'is_sale_unit' => true]);

        $this->actingAs($user)->putJson('/api/v1/products/'.$product->id, [
            'unit_id' => $bottle->id,
            'name' => 'ကော်ဖီ',
            'purchase_price' => 60,
            'selling_price' => 350,
            'is_active' => true,
            'product_units' => [
                ['unit_id' => $pack->id, 'conversion_factor' => 10, 'selling_price' => 3300],
                ['unit_id' => $box->id, 'conversion_factor' => 0, 'selling_price' => 76000],
            ],
        ])->assertStatus(422)->assertJsonValidationErrors('product_units.1.conversion_factor');

        $this->actingAs($user)->putJson('/api/v1/products/'.$product->id, [
            'unit_id' => $bottle->id,
            'name' => 'ကော်ဖီ',
            'purchase_price' => 60,
            'selling_price' => 350,
            'is_active' => true,
            'product_units' => [
                ['unit_id' => $pack->id, 'conversion_factor' => 10, 'selling_price' => 3300],
                ['unit_id' => $box->id, 'conversion_factor' => 240, 'selling_price' => 76000],
            ],
        ])->assertOk()->assertJsonPath('product_units.1.conversion_factor', 240);

        $this->assertDatabaseHas('product_units', ['product_id' => $product->id, 'unit_id' => $box->id, 'conversion_factor' => 240]);
        $this->assertDatabaseHas('products', ['id' => $product->id, 'stock' => 480]);
    }

    public function test_inventory_default_cost_uses_base_unit_value_and_pack_cost_converts(): void
    {
        $user = User::factory()->create();
        $piece = Unit::create(['name' => 'အပိုင်း', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $packet = Unit::create(['name' => 'အထုပ်', 'base_unit_id' => $piece->id, 'base_value' => 10, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $card = Unit::create(['name' => 'ကတ်', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $product = Product::create([
            'unit_id' => $packet->id,
            'name' => 'ကော်ဖီ',
            'purchase_price' => 6,
            'selling_price' => 350,
            'stock' => 480,
            'is_active' => true,
            'created_by' => $user->id,
            'updated_by' => $user->id,
        ]);
        $product->productUnits()->create(['unit_id' => $card->id, 'conversion_factor' => 10, 'selling_price' => 3300, 'is_sale_unit' => true]);

        $this->actingAs($user)->postJson('/api/v1/inventory/adjustments', [
            'product_id' => $product->id,
            'unit_id' => $card->id,
            'type' => 'in',
            'quantity' => 2,
            'unit_cost' => 600,
        ])->assertCreated()->assertJsonPath('quantity', 20)->assertJsonPath('unit_cost', '60');

        $this->actingAs($user)->postJson('/api/v1/inventory/adjustments', [
            'product_id' => $product->id,
            'unit_id' => $card->id,
            'type' => 'in',
            'quantity' => 1,
        ])->assertCreated()->assertJsonPath('quantity', 10)->assertJsonPath('unit_cost', '60');
    }
}
