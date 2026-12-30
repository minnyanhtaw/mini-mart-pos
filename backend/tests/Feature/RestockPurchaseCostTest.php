<?php

namespace Tests\Feature;

use App\Models\Product;
use App\Models\SaleItem;
use App\Models\StockMovement;
use App\Models\Unit;
use App\Models\User;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Testing\Fluent\AssertableJson;
use Tests\TestCase;

class RestockPurchaseCostTest extends TestCase
{
    use RefreshDatabase;

    private function makeUnit(User $user, string $name, int $baseValue = 1): Unit
    {
        return Unit::create([
            'name' => $name,
            'base_value' => $baseValue,
            'created_by' => $user->id,
            'updated_by' => $user->id,
        ]);
    }

    public function test_creation_in_card_converts_to_base_cost_and_records_base_cost_on_opening_movement(): void
    {
        $user = User::factory()->create();
        $bottle = $this->makeUnit($user, 'ပုလင်း');
        $card = $this->makeUnit($user, 'ကတ်', 5);

        $response = $this->actingAs($user)->postJson('/api/v1/products', [
            'unit_id' => $bottle->id,
            'name' => 'သောက်ရေ',
            'purchase_price' => 5000,
            'selling_price' => 1300,
            'restock_unit_id' => $card->id,
            'restock_quantity' => 2,
            'restock_cost' => 5000,
            'is_active' => true,
            'product_units' => [
                ['unit_id' => $card->id, 'conversion_factor' => 5, 'selling_price' => 6200],
            ],
        ]);

        $response->assertCreated()
            ->assertJsonPath('purchase_price', '1000')
            ->assertJsonPath('stock', 10);

        $productId = $response->json('id');
        $this->assertDatabaseHas('stock_movements', [
            'product_id' => $productId,
            'type' => 'opening',
            'unit_id' => $card->id,
            'quantity' => 10,
            'unit_cost' => 1000,
        ]);

        $this->actingAs($user)->getJson('/api/v1/stock-movements?product_id='.$productId)
            ->assertOk()
            ->assertJsonPath('data.0.unit_cost', '1000')
            ->assertJsonPath('data.0.entry_conversion', 5)
            ->assertJsonPath('data.0.purchase_unit_cost', '5000')
            ->assertJsonPath('data.0.purchase_quantity', 2);

        $explicitPack = $this->actingAs($user)->postJson('/api/v1/products', [
            'unit_id' => $bottle->id,
            'name' => 'အထုပ်ဈေးတန်သောရေ',
            'purchase_price' => 100,
            'selling_price' => 200,
            'is_active' => true,
            'product_units' => [
                ['unit_id' => $card->id, 'conversion_factor' => 12, 'purchase_price' => 1100, 'selling_price' => 2000],
            ],
        ])->assertCreated()->assertJsonPath('product_units.0.purchase_price', '1100');

        $this->assertDatabaseHas('product_units', [
            'product_id' => $explicitPack->json('id'),
            'unit_id' => $card->id,
            'purchase_price' => 1100,
        ]);
    }

    public function test_restock_updates_current_cost_everywhere_and_keeps_prior_purchase_and_sale_records_intact(): void
    {
        $user = User::factory()->create();
        $bottle = $this->makeUnit($user, 'ပုလင်း');
        $card = $this->makeUnit($user, 'ကတ်', 5);

        $created = $this->actingAs($user)->postJson('/api/v1/products', [
            'unit_id' => $bottle->id,
            'name' => 'သောက်ရေ',
            'purchase_price' => 1000,
            'selling_price' => 1500,
            'restock_unit_id' => $card->id,
            'restock_quantity' => 2,
            'restock_cost' => 5000,
            'is_active' => true,
            'product_units' => [
                ['unit_id' => $card->id, 'conversion_factor' => 5, 'selling_price' => 7000],
            ],
        ])->assertCreated();
        $productId = (int) $created->json('id');

        $openingMovementId = StockMovement::query()->where('product_id', $productId)->where('type', 'opening')->firstOrFail()->id;

        $firstSale = $this->actingAs($user)->postJson('/api/v1/sales', [
            'payment_method' => 'cash',
            'items' => [['product_id' => $productId, 'unit_id' => $bottle->id, 'quantity' => 2]],
        ])->assertCreated();
        $firstSaleItemId = (int) $firstSale->json('items.0.id');
        $this->assertDatabaseHas('sale_items', ['id' => $firstSaleItemId, 'quantity' => 2, 'cost_price' => 1000]);
        $this->assertDatabaseHas('products', ['id' => $productId, 'stock' => 8]);

        $restock = $this->actingAs($user)->postJson('/api/v1/inventory/adjustments', [
            'product_id' => $productId,
            'unit_id' => $card->id,
            'type' => 'in',
            'quantity' => 3,
            'unit_cost' => 6000,
        ]);

        $restock->assertCreated()
            ->assertJsonPath('type', 'in')
            ->assertJsonPath('quantity', 15)
            ->assertJsonPath('unit_cost', '1200')
            ->assertJsonPath('entry_conversion', 5)
            ->assertJsonPath('purchase_unit_cost', '6000')
            ->assertJsonPath('purchase_quantity', 3)
            ->assertJsonPath('total_cost', '18000')
            ->assertJsonPath('product.stock', 23)
            ->assertJsonPath('product.purchase_price', '1200');

        $this->assertDatabaseHas('products', ['id' => $productId, 'stock' => 23, 'purchase_price' => 1200]);
        $this->assertDatabaseHas('product_units', ['product_id' => $productId, 'unit_id' => $card->id, 'purchase_price' => 6000]);

        $opening = StockMovement::query()->findOrFail($openingMovementId);
        $this->assertSame('1000', $opening->fresh()->unit_cost);
        $this->assertSame(10, (int) $opening->quantity);
        $this->assertSame($card->id, (int) $opening->unit_id);

        $this->actingAs($user)->getJson('/api/v1/stock-movements?product_id='.$productId.'&per_page=50')
            ->assertOk()
            ->assertJson(fn (AssertableJson $json) => $json
                ->has('data', 3)
                ->where('data.0.type', 'in')
                ->where('data.0.purchase_unit_cost', '6000')
                ->where('data.1.type', 'sale')
                ->where('data.1.unit_cost', '1000')
                ->where('data.1.purchase_unit_cost', '1000')
                ->where('data.2.type', 'opening')
                ->where('data.2.unit_cost', '1000')
                ->where('data.2.entry_conversion', 5)
                ->where('data.2.purchase_unit_cost', '5000')
                ->where('data.2.purchase_quantity', 2)
                ->etc()
            );

        $this->actingAs($user)->getJson('/api/v1/products/'.$productId)
            ->assertOk()
            ->assertJsonPath('purchase_price', '1200')
            ->assertJsonPath('product_units.0.purchase_price', '6000');

        $this->actingAs($user)->patchJson('/api/v1/products/'.$productId.'/prices', [
            'selling_price' => 1600,
            'product_units' => [
                ['id' => $this->actingAs($user)->getJson('/api/v1/products/'.$productId)->json('product_units.0.id'), 'selling_price' => 7500],
            ],
        ])->assertOk()
            ->assertJsonPath('purchase_price', '1200')
            ->assertJsonPath('product_units.0.purchase_price', '6000');

        $bottleSale = $this->actingAs($user)->postJson('/api/v1/sales', [
            'payment_method' => 'cash',
            'items' => [['product_id' => $productId, 'unit_id' => $bottle->id, 'quantity' => 1]],
        ])->assertCreated();
        $cardSale = $this->actingAs($user)->postJson('/api/v1/sales', [
            'payment_method' => 'cash',
            'items' => [['product_id' => $productId, 'unit_id' => $card->id, 'quantity' => 1]],
        ])->assertCreated();

        $costs = SaleItem::query()->orderBy('id')->get(['quantity', 'cost_price'])->map(fn (SaleItem $item) => [(int) $item->quantity, (int) $item->cost_price])->all();
        $this->assertSame([[2, 1000], [1, 1200], [1, 6000]], $costs);
        $this->assertDatabaseHas('sale_items', ['id' => $firstSaleItemId, 'cost_price' => 1000]);
        $this->assertDatabaseHas('products', ['id' => $productId, 'stock' => 17]);
        $this->assertSame(1200, (int) Product::query()->findOrFail($productId)->purchase_price);
        $this->assertNotNull($bottleSale->json('id'));
        $this->assertNotNull($cardSale->json('id'));

        $this->actingAs($user)->getJson('/api/v1/reports/summary')
            ->assertOk()
            ->assertJsonPath('sales_total', 3000 + 1600 + 7500)
            ->assertJsonPath('cogs', '9200')
            ->assertJsonPath('gross_profit', '2900');
    }

    public function test_restock_without_unit_cost_uses_current_purchase_price_not_last_sale_cost_or_base_value(): void
    {
        $user = User::factory()->create();
        $bottle = $this->makeUnit($user, 'ပုလင်း');
        $card = $this->makeUnit($user, 'ကတ်', 10);

        $product = Product::create([
            'unit_id' => $bottle->id,
            'name' => 'ထမင်းဆန်',
            'purchase_price' => 150,
            'selling_price' => 200,
            'stock' => 24,
            'is_active' => true,
            'created_by' => $user->id,
            'updated_by' => $user->id,
        ]);
        $product->productUnits()->create([
            'unit_id' => $card->id,
            'conversion_factor' => 12,
            'purchase_price' => 1800,
            'selling_price' => 2500,
            'is_sale_unit' => true,
        ]);

        $this->actingAs($user)->postJson('/api/v1/sales', [
            'payment_method' => 'cash',
            'items' => [['product_id' => $product->id, 'unit_id' => $card->id, 'quantity' => 1]],
        ])->assertCreated();
        $this->assertDatabaseHas('stock_movements', ['product_id' => $product->id, 'type' => 'sale', 'unit_cost' => 1800, 'unit_id' => null]);

        $this->actingAs($user)->postJson('/api/v1/inventory/adjustments', [
            'product_id' => $product->id,
            'type' => 'in',
            'quantity' => 5,
        ])->assertCreated()
            ->assertJsonPath('unit_cost', '150')
            ->assertJsonPath('purchase_unit_cost', '150')
            ->assertJsonPath('quantity', 5);

        $this->assertDatabaseHas('products', ['id' => $product->id, 'stock' => 17, 'purchase_price' => 150]);

        $this->actingAs($user)->postJson('/api/v1/inventory/adjustments', [
            'product_id' => $product->id,
            'unit_id' => $card->id,
            'type' => 'in',
            'quantity' => 1,
        ])->assertCreated()
            ->assertJsonPath('unit_cost', '150')
            ->assertJsonPath('purchase_unit_cost', '1800')
            ->assertJsonPath('quantity', 12);

        $this->assertDatabaseHas('products', ['id' => $product->id, 'stock' => 29, 'purchase_price' => 150]);
    }

    public function test_chained_multi_unit_restock_syncs_all_unit_costs_and_survives_product_edit(): void
    {
        $user = User::factory()->create();
        $bottle = $this->makeUnit($user, 'ပုလင်း');
        $sleeve = $this->makeUnit($user, 'ဖာကတ်', 5);
        $card = $this->makeUnit($user, 'ကတ်', 20);

        $created = $this->actingAs($user)->postJson('/api/v1/products', [
            'unit_id' => $bottle->id,
            'name' => 'မန်ကျည်းသီးဖျော်ရည်',
            'purchase_price' => 500,
            'selling_price' => 600,
            'restock_unit_id' => $card->id,
            'restock_quantity' => 1,
            'restock_cost' => 10000,
            'is_active' => true,
            'product_units' => [
                ['unit_id' => $sleeve->id, 'conversion_factor' => 5, 'selling_price' => 3000],
                ['unit_id' => $card->id, 'conversion_factor' => 4, 'selling_price' => 12000],
            ],
        ])->assertCreated()->assertJsonPath('purchase_price', '500');

        $productId = (int) $created->json('id');
        $sleeveRowId = (int) $created->json('product_units.0.id');
        $cardRowId = (int) $created->json('product_units.1.id');

        $this->actingAs($user)->postJson('/api/v1/inventory/adjustments', [
            'product_id' => $productId,
            'unit_id' => $card->id,
            'type' => 'in',
            'quantity' => 2,
            'unit_cost' => 25000,
        ])->assertCreated()
            ->assertJsonPath('unit_cost', '1250')
            ->assertJsonPath('purchase_unit_cost', '25000')
            ->assertJsonPath('purchase_quantity', 2);

        $this->assertDatabaseHas('products', ['id' => $productId, 'purchase_price' => 1250, 'stock' => 60]);
        $this->assertDatabaseHas('product_units', ['id' => $sleeveRowId, 'purchase_price' => 6250]);
        $this->assertDatabaseHas('product_units', ['id' => $cardRowId, 'purchase_price' => 25000]);

        foreach ([[$bottle->id, 1, 1250], [$sleeve->id, 1, 6250], [$card->id, 1, 25000]] as [$unitId, $qty, $cost]) {
            $this->actingAs($user)->postJson('/api/v1/sales', [
                'payment_method' => 'cash',
                'items' => [['product_id' => $productId, 'unit_id' => $unitId, 'quantity' => $qty]],
            ])->assertCreated();
            $this->assertDatabaseHas('sale_items', ['unit_id' => $unitId, 'quantity' => $qty, 'cost_price' => $cost]);
        }
        $this->assertDatabaseHas('products', ['id' => $productId, 'stock' => 34]);

        $this->actingAs($user)->putJson('/api/v1/products/'.$productId, [
            'unit_id' => $bottle->id,
            'name' => 'မန်ကျည်းသီးဖျော်ရည် (ပြင်ဆင်)',
            'purchase_price' => 1250,
            'selling_price' => 650,
            'stock' => 999,
            'is_active' => true,
            'product_units' => [
                ['unit_id' => $sleeve->id, 'conversion_factor' => 5, 'selling_price' => 3200],
                ['unit_id' => $card->id, 'conversion_factor' => 4, 'selling_price' => 13000],
            ],
        ])->assertOk()
            ->assertJsonPath('purchase_price', '1250')
            ->assertJsonPath('stock', 34);

        $this->assertDatabaseCount('stock_movements', 5);
        $this->assertDatabaseHas('stock_movements', ['product_id' => $productId, 'type' => 'opening', 'unit_cost' => 500, 'quantity' => 20]);

        $this->actingAs($user)->postJson('/api/v1/sales', [
            'payment_method' => 'cash',
            'items' => [['product_id' => $productId, 'unit_id' => $sleeve->id, 'quantity' => 1]],
        ])->assertCreated();
        $this->assertDatabaseHas('sale_items', ['unit_id' => $sleeve->id, 'quantity' => 1, 'cost_price' => 6250]);
        $this->assertDatabaseHas('products', ['id' => $productId, 'stock' => 29]);
    }

    public function test_decimal_base_cost_and_out_movements_follow_cost_policy(): void
    {
        $user = User::factory()->create();
        $bottle = $this->makeUnit($user, 'ပုလင်း');
        $pack = $this->makeUnit($user, 'အထုပ်');

        $product = Product::create([
            'unit_id' => $bottle->id,
            'name' => 'ဘီးစက္ဌတ်',
            'purchase_price' => 100,
            'selling_price' => 200,
            'stock' => 30,
            'is_active' => true,
            'created_by' => $user->id,
            'updated_by' => $user->id,
        ]);
        $product->productUnits()->create([
            'unit_id' => $pack->id,
            'conversion_factor' => 3,
            'purchase_price' => 300,
            'selling_price' => 600,
            'is_sale_unit' => true,
        ]);

        $this->actingAs($user)->postJson('/api/v1/inventory/adjustments', [
            'product_id' => $product->id,
            'unit_id' => $pack->id,
            'type' => 'in',
            'quantity' => 1,
            'unit_cost' => 1000,
        ])->assertCreated()->assertJsonPath('unit_cost', '333.3333333333')->assertJsonPath('purchase_unit_cost', '1000');
        $this->assertDatabaseHas('products', ['id' => $product->id, 'purchase_price' => '333.3333333333']);
        $this->assertDatabaseHas('product_units', ['product_id' => $product->id, 'unit_id' => $pack->id, 'purchase_price' => 1000]);

        $this->actingAs($user)->postJson('/api/v1/inventory/adjustments', [
            'product_id' => $product->id,
            'unit_id' => $pack->id,
            'type' => 'in',
            'quantity' => 1,
            'unit_cost' => 1001,
        ])->assertCreated()->assertJsonPath('unit_cost', '333.6666666667')->assertJsonPath('purchase_unit_cost', '1001');
        $this->assertDatabaseHas('products', ['id' => $product->id, 'purchase_price' => '333.6666666667']);
        $this->assertDatabaseHas('product_units', ['product_id' => $product->id, 'unit_id' => $pack->id, 'purchase_price' => 1001]);

        $stockBeforeOut = (int) $product->fresh()->stock;
        $this->actingAs($user)->postJson('/api/v1/inventory/adjustments', [
            'product_id' => $product->id,
            'unit_id' => $pack->id,
            'type' => 'out',
            'quantity' => 2,
            'unit_cost' => 99999,
        ])->assertCreated();
        $this->assertDatabaseHas('products', ['id' => $product->id, 'purchase_price' => '333.6666666667', 'stock' => $stockBeforeOut - 6]);
        $this->assertDatabaseHas('product_units', ['product_id' => $product->id, 'unit_id' => $pack->id, 'purchase_price' => 1001]);

        $this->actingAs($user)->postJson('/api/v1/inventory/adjustments', [
            'product_id' => $product->id,
            'type' => 'opening',
            'quantity' => 1,
            'unit_cost' => 601,
        ])->assertCreated()->assertJsonPath('unit_cost', '601');
        $this->assertDatabaseHas('products', ['id' => $product->id, 'purchase_price' => '601']);
    }

    public function test_invalid_or_insufficient_adjustments_and_unauthenticated_requests_change_nothing(): void
    {
        $user = User::factory()->create();
        $bottle = $this->makeUnit($user, 'ပုလင်း');
        $card = $this->makeUnit($user, 'ကတ်');
        $foreignUnit = $this->makeUnit($user, 'ဗီး');

        $product = Product::create([
            'unit_id' => $bottle->id,
            'name' => 'ဆပ်ပြား',
            'purchase_price' => 100,
            'selling_price' => 200,
            'stock' => 10,
            'is_active' => true,
            'created_by' => $user->id,
            'updated_by' => $user->id,
        ]);
        $product->productUnits()->create([
            'unit_id' => $card->id,
            'conversion_factor' => 5,
            'selling_price' => 900,
            'is_sale_unit' => true,
        ]);

        $this->postJson('/api/v1/inventory/adjustments', [
            'product_id' => $product->id,
            'type' => 'in',
            'quantity' => 1,
            'unit_cost' => 500,
        ])->assertUnauthorized();

        $this->actingAs($user)->postJson('/api/v1/inventory/adjustments', [
            'product_id' => $product->id,
            'unit_id' => $card->id,
            'type' => 'out',
            'quantity' => 3,
            'unit_cost' => 800,
        ])->assertStatus(422)->assertJsonValidationErrors('quantity');

        $this->actingAs($user)->postJson('/api/v1/inventory/adjustments', [
            'product_id' => $product->id,
            'unit_id' => $foreignUnit->id,
            'type' => 'in',
            'quantity' => 1,
            'unit_cost' => 800,
        ])->assertStatus(422)->assertJsonValidationErrors('unit_id');

        foreach (['-5', '1.12345678901', 'abc', '1e-3'] as $badCost) {
            $this->actingAs($user)->postJson('/api/v1/inventory/adjustments', [
                'product_id' => $product->id,
                'type' => 'in',
                'quantity' => 1,
                'unit_cost' => $badCost,
            ])->assertStatus(422)->assertJsonValidationErrors('unit_cost');
        }

        $this->assertDatabaseHas('products', ['id' => $product->id, 'stock' => 10, 'purchase_price' => 100]);
        $this->assertDatabaseHas('product_units', ['product_id' => $product->id, 'unit_id' => $card->id, 'purchase_price' => null]);
        $this->assertDatabaseCount('stock_movements', 0);
    }
}
