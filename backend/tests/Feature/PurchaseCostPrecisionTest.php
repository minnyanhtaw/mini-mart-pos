<?php

namespace Tests\Feature;

use App\Models\Product;
use App\Models\SaleItem;
use App\Models\StockMovement;
use App\Models\Unit;
use App\Models\User;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

class PurchaseCostPrecisionTest extends TestCase
{
    use RefreshDatabase;

    private User $user;

    protected function setUp(): void
    {
        parent::setUp();
        $this->user = User::factory()->create();
    }

    public function test_a_card_of_six_bottles_at_5000_reconciles_without_losing_precision(): void
    {
        [$bottle, $card] = $this->bottleAndCard();

        $created = $this->createProduct([
            'unit_id' => $bottle->id,
            'name' => 'Water 5000',
            'purchase_price' => '5000',
            'selling_price' => 1000,
            'stock' => 0,
            'restock_unit_id' => $card->id,
            'restock_quantity' => 1,
            'restock_cost' => '5000',
            'product_units' => [
                ['unit_id' => $card->id, 'conversion_factor' => 6, 'selling_price' => 10000],
            ],
        ]);

        $created->assertJsonPath('purchase_price', '833.3333333333')
            ->assertJsonPath('stock', 6)
            ->assertJsonPath('selling_price', 1000)
            ->assertJsonPath('product_units.0.purchase_price', '5000')
            ->assertJsonPath('product_units.0.selling_price', 10000)
            ->assertJsonPath('product_units.0.conversion_factor', 6);

        $productId = (int) $created->json('id');

        $this->actingAs($this->user)->getJson('/api/v1/stock-movements?product_id='.$productId)
            ->assertOk()
            ->assertJsonPath('data.0.type', 'opening')
            ->assertJsonPath('data.0.quantity', 6)
            ->assertJsonPath('data.0.unit_cost', '833.3333333333')
            ->assertJsonPath('data.0.entry_conversion', 6)
            ->assertJsonPath('data.0.conversion_factor', 6)
            ->assertJsonPath('data.0.purchase_quantity', 1)
            ->assertJsonPath('data.0.purchase_unit_cost', '5000')
            ->assertJsonPath('data.0.total_cost', '5000');

        $this->actingAs($this->user)->getJson('/api/v1/reports/summary')
            ->assertOk()
            ->assertJsonPath('cogs', '0')
            ->assertJsonPath('inventory_value', '5000');

        $this->actingAs($this->user)->postJson('/api/v1/inventory/adjustments', [
            'product_id' => $productId,
            'type' => 'in',
            'quantity' => 1,
            'unit_id' => $card->id,
            'unit_cost' => '5000',
        ])->assertCreated()
            ->assertJsonPath('unit_cost', '833.3333333333')
            ->assertJsonPath('purchase_unit_cost', '5000')
            ->assertJsonPath('purchase_quantity', 1)
            ->assertJsonPath('total_cost', '5000')
            ->assertJsonPath('entry_conversion', 6)
            ->assertJsonPath('quantity', 6)
            ->assertJsonPath('product.stock', 12)
            ->assertJsonPath('product.purchase_price', '833.3333333333');

        $this->actingAs($this->user)->getJson('/api/v1/reports/summary')
            ->assertOk()
            ->assertJsonPath('inventory_value', '10000');
    }

    public function test_b_quantities_one_two_three_six_bottles_cost_exactly(): void
    {
        [$bottle, $card] = $this->bottleAndCard();

        $created = $this->createProduct([
            'unit_id' => $bottle->id,
            'name' => 'Water B',
            'purchase_price' => '833.3333333333',
            'selling_price' => 1000,
            'stock' => 24,
            'restock_unit_id' => $bottle->id,
            'product_units' => [
                ['unit_id' => $card->id, 'conversion_factor' => 6, 'selling_price' => 10000],
            ],
        ]);

        $created->assertJsonPath('purchase_price', '833.3333333333')
            ->assertJsonPath('stock', 24)
            ->assertJsonPath('product_units.0.purchase_price', null);

        $productId = (int) $created->json('id');

        $steps = [
            [1, 1000, 1000, '833.33', '166.67', '19166.67', '-833.33', 23],
            [2, 2000, 3000, '2500', '500', '17500', '-1666.67', 21],
            [3, 3000, 6000, '5000', '1000', '15000', '-2500', 18],
            [6, 6000, 12000, '10000', '2000', '10000', '-5000', 12],
        ];

        foreach ($steps as [$qty, $lineTotal, $salesTotal, $cogs, $grossProfit, $inventoryValue, $movementTotal, $stock]) {
            $sale = $this->actingAs($this->user)->postJson('/api/v1/sales', [
                'payment_method' => 'cash',
                'items' => [['product_id' => $productId, 'unit_id' => $bottle->id, 'quantity' => $qty, 'unit_price' => 1000]],
            ])->assertCreated();

            $sale->assertJsonPath('items.0.cost_price', '833.3333333333')
                ->assertJsonPath('items.0.quantity', $qty)
                ->assertJsonPath('items.0.unit_price', 1000)
                ->assertJsonPath('items.0.line_total', $lineTotal)
                ->assertJsonPath('grand_total', $lineTotal);

            $movement = StockMovement::query()
                ->where('product_id', $productId)
                ->where('type', 'sale')
                ->latest('id')
                ->firstOrFail();

            $this->assertSame('-'.$qty, (string) $movement->quantity);
            $this->assertSame('833.3333333333', $movement->unit_cost);
            $this->assertSame(1, $movement->conversion_factor);
            $this->assertSame(-$qty, $movement->purchase_quantity);
            $this->assertSame('833.3333333333', $movement->purchase_unit_cost);
            $this->assertSame($movementTotal, $movement->total_cost);

            $this->actingAs($this->user)->getJson('/api/v1/reports/summary')
                ->assertOk()
                ->assertJsonPath('sales_total', $salesTotal)
                ->assertJsonPath('cogs', $cogs)
                ->assertJsonPath('gross_profit', $grossProfit)
                ->assertJsonPath('inventory_value', $inventoryValue);

            $this->assertSame($stock, Product::query()->findOrFail($productId)->stock);
        }

        $this->actingAs($this->user)->getJson('/api/v1/dashboard')
            ->assertOk()
            ->assertJsonPath('stats.today_profit', '2000');
    }

    public function test_c_chained_box_strip_tablet_uses_10x10_equals_100_conversion(): void
    {
        $tablet = $this->makeUnit('Tablet');
        $strip = $this->makeUnit('Strip');
        $box = $this->makeUnit('Box');

        $created = $this->createProduct([
            'unit_id' => $tablet->id,
            'name' => 'Tablet Chain',
            'purchase_price' => '50000',
            'selling_price' => 150,
            'stock' => 0,
            'restock_unit_id' => $box->id,
            'restock_quantity' => 2,
            'restock_cost' => '50000',
            'product_units' => [
                ['unit_id' => $strip->id, 'conversion_factor' => 10, 'selling_price' => 1200],
                ['unit_id' => $box->id, 'conversion_factor' => 10, 'selling_price' => 11500],
            ],
        ]);

        $created->assertJsonPath('purchase_price', '500')
            ->assertJsonPath('stock', 200)
            ->assertJsonPath('product_units.0.purchase_price', '5000')
            ->assertJsonPath('product_units.0.conversion_factor', 10)
            ->assertJsonPath('product_units.1.purchase_price', '50000')
            ->assertJsonPath('product_units.1.conversion_factor', 10);

        $productId = (int) $created->json('id');

        $this->actingAs($this->user)->getJson('/api/v1/stock-movements?product_id='.$productId)
            ->assertOk()
            ->assertJsonPath('data.0.entry_conversion', 100)
            ->assertJsonPath('data.0.purchase_quantity', 2)
            ->assertJsonPath('data.0.purchase_unit_cost', '50000')
            ->assertJsonPath('data.0.unit_cost', '500')
            ->assertJsonPath('data.0.total_cost', '100000');

        $this->actingAs($this->user)->postJson('/api/v1/inventory/adjustments', [
            'product_id' => $productId,
            'type' => 'in',
            'quantity' => 1,
            'unit_id' => $box->id,
            'unit_cost' => '12345',
        ])->assertCreated()
            ->assertJsonPath('unit_cost', '123.45')
            ->assertJsonPath('purchase_unit_cost', '12345')
            ->assertJsonPath('purchase_quantity', 1)
            ->assertJsonPath('total_cost', '12345')
            ->assertJsonPath('entry_conversion', 100);

        $this->actingAs($this->user)->getJson('/api/v1/products/'.$productId)
            ->assertOk()
            ->assertJsonPath('purchase_price', '123.45')
            ->assertJsonPath('product_units.0.purchase_price', '1234.5')
            ->assertJsonPath('product_units.1.purchase_price', '12345')
            ->assertJsonPath('product_units.0.selling_price', 1200)
            ->assertJsonPath('product_units.1.selling_price', 11500);

        $boxSale = $this->actingAs($this->user)->postJson('/api/v1/sales', [
            'payment_method' => 'cash',
            'items' => [['product_id' => $productId, 'unit_id' => $box->id, 'quantity' => 1]],
        ])->assertCreated();

        $boxSale->assertJsonPath('items.0.cost_price', '12345')
            ->assertJsonPath('items.0.quantity', 1)
            ->assertJsonPath('items.0.unit_price', 11500)
            ->assertJsonPath('grand_total', 11500);

        $stripSale = $this->actingAs($this->user)->postJson('/api/v1/sales', [
            'payment_method' => 'cash',
            'items' => [['product_id' => $productId, 'unit_id' => $strip->id, 'quantity' => 2]],
        ])->assertCreated();

        $stripSale->assertJsonPath('items.0.cost_price', '1234.5')
            ->assertJsonPath('items.0.quantity', 2)
            ->assertJsonPath('items.0.unit_price', 1200)
            ->assertJsonPath('grand_total', 2400);

        $this->assertSame(180, Product::query()->findOrFail($productId)->stock);
    }

    public function test_d_restock_updates_current_cost_and_stock_preserving_history_and_rollback(): void
    {
        [$bottle, $card] = $this->bottleAndCard();

        $created = $this->createProduct([
            'unit_id' => $bottle->id,
            'name' => 'Water D',
            'purchase_price' => '1000',
            'selling_price' => 1500,
            'stock' => 12,
            'restock_unit_id' => $bottle->id,
            'product_units' => [
                ['unit_id' => $card->id, 'conversion_factor' => 6, 'selling_price' => 8000],
            ],
        ]);

        $productId = (int) $created->json('id');
        $openingId = StockMovement::query()->where('product_id', $productId)->where('type', 'opening')->value('id');

        $firstSale = $this->actingAs($this->user)->postJson('/api/v1/sales', [
            'payment_method' => 'cash',
            'items' => [['product_id' => $productId, 'unit_id' => $bottle->id, 'quantity' => 2, 'unit_price' => 1500]],
        ])->assertCreated();

        $saleItemId = (int) $firstSale->json('items.0.id');
        $saleMovementId = (int) StockMovement::query()->where('product_id', $productId)->where('type', 'sale')->value('id');
        $this->assertSame('1000', $firstSale->json('items.0.cost_price'));

        $this->actingAs($this->user)->postJson('/api/v1/inventory/adjustments', [
            'product_id' => $productId,
            'type' => 'in',
            'quantity' => 3,
            'unit_id' => $card->id,
            'unit_cost' => '5000',
        ])->assertCreated()
            ->assertJsonPath('unit_cost', '833.3333333333')
            ->assertJsonPath('purchase_unit_cost', '5000')
            ->assertJsonPath('total_cost', '15000')
            ->assertJsonPath('purchase_quantity', 3)
            ->assertJsonPath('quantity', 18)
            ->assertJsonPath('product.stock', 28)
            ->assertJsonPath('product.purchase_price', '833.3333333333');

        $this->assertSame('1000', SaleItem::query()->findOrFail($saleItemId)->cost_price);
        $this->assertSame('1000', StockMovement::query()->findOrFail($openingId)->fresh()->unit_cost);
        $this->assertSame('1000', StockMovement::query()->findOrFail($saleMovementId)->fresh()->unit_cost);
        $this->assertSame('833.3333333333', StockMovement::query()->where('type', 'in')->firstOrFail()->unit_cost);

        $this->actingAs($this->user)->getJson('/api/v1/products/'.$productId)
            ->assertOk()
            ->assertJsonPath('purchase_price', '833.3333333333')
            ->assertJsonPath('stock', 28)
            ->assertJsonPath('product_units.0.purchase_price', '5000')
            ->assertJsonPath('product_units.0.selling_price', 8000);

        $this->actingAs($this->user)->postJson('/api/v1/sales', [
            'payment_method' => 'cash',
            'items' => [['product_id' => $productId, 'unit_id' => $card->id, 'quantity' => 1]],
        ])->assertCreated()
            ->assertJsonPath('items.0.cost_price', '5000')
            ->assertJsonPath('items.0.unit_price', 8000)
            ->assertJsonPath('grand_total', 8000);

        $movementCount = StockMovement::query()->count();

        $this->actingAs($this->user)->postJson('/api/v1/inventory/adjustments', [
            'product_id' => $productId,
            'type' => 'out',
            'quantity' => 100,
            'unit_id' => $card->id,
            'unit_cost' => '99999',
        ])->assertUnprocessable()->assertJsonValidationErrors('quantity');

        $this->actingAs($this->user)->postJson('/api/v1/inventory/adjustments', [
            'product_id' => $productId,
            'type' => 'in',
            'quantity' => 1,
            'unit_id' => $card->id,
            'unit_cost' => '12.12345678901',
        ])->assertUnprocessable()->assertJsonValidationErrors('unit_cost');

        $fresh = Product::query()->findOrFail($productId);
        $this->assertSame(22, $fresh->stock);
        $this->assertSame('833.3333333333', $fresh->purchase_price);
        $this->assertSame($movementCount, StockMovement::query()->count());
        $this->assertSame('1000', SaleItem::query()->findOrFail($saleItemId)->cost_price);
    }

    public function test_e_selling_prices_unchanged_by_restock_and_independently_editable(): void
    {
        [$bottle, $card] = $this->bottleAndCard();

        $created = $this->createProduct([
            'unit_id' => $bottle->id,
            'name' => 'Price Independence',
            'purchase_price' => '1000',
            'selling_price' => 1500,
            'wholesale_price' => 1400,
            'stock' => 6,
            'restock_unit_id' => $bottle->id,
            'product_units' => [
                ['unit_id' => $card->id, 'conversion_factor' => 6, 'selling_price' => 9000, 'wholesale_price' => 8500],
            ],
        ]);

        $productId = (int) $created->json('id');
        $cardRowId = (int) $created->json('product_units.0.id');

        $this->actingAs($this->user)->postJson('/api/v1/inventory/adjustments', [
            'product_id' => $productId,
            'type' => 'in',
            'quantity' => 2,
            'unit_id' => $card->id,
            'unit_cost' => '12000',
        ])->assertCreated()->assertJsonPath('product.purchase_price', '2000');

        $this->actingAs($this->user)->getJson('/api/v1/products/'.$productId)
            ->assertOk()
            ->assertJsonPath('selling_price', 1500)
            ->assertJsonPath('wholesale_price', 1400)
            ->assertJsonPath('purchase_price', '2000')
            ->assertJsonPath('product_units.0.selling_price', 9000)
            ->assertJsonPath('product_units.0.wholesale_price', 8500)
            ->assertJsonPath('product_units.0.purchase_price', '12000');

        $this->actingAs($this->user)->patchJson('/api/v1/products/'.$productId.'/prices', [
            'selling_price' => 1600,
            'wholesale_price' => 1450,
            'product_units' => [
                ['id' => $cardRowId, 'selling_price' => 9800, 'wholesale_price' => 9200],
            ],
        ])->assertOk()
            ->assertJsonPath('selling_price', 1600)
            ->assertJsonPath('wholesale_price', 1450)
            ->assertJsonPath('purchase_price', '2000')
            ->assertJsonPath('product_units.0.selling_price', 9800)
            ->assertJsonPath('product_units.0.purchase_price', '12000');

        $this->actingAs($this->user)->postJson('/api/v1/sales', [
            'payment_method' => 'cash',
            'items' => [['product_id' => $productId, 'unit_id' => $card->id, 'quantity' => 1, 'unit_price' => 12345]],
        ])->assertCreated()
            ->assertJsonPath('items.0.cost_price', '12000')
            ->assertJsonPath('items.0.unit_price', 12345)
            ->assertJsonPath('items.0.line_total', 12345);

        $this->actingAs($this->user)->postJson('/api/v1/inventory/adjustments', [
            'product_id' => $productId,
            'type' => 'in',
            'quantity' => 1,
            'unit_id' => $card->id,
            'unit_cost' => '15000',
        ])->assertCreated();

        $this->actingAs($this->user)->getJson('/api/v1/products/'.$productId)
            ->assertOk()
            ->assertJsonPath('selling_price', 1600)
            ->assertJsonPath('purchase_price', '2500')
            ->assertJsonPath('product_units.0.selling_price', 9800)
            ->assertJsonPath('product_units.0.purchase_price', '15000');
    }

    public function test_f_cross_platform_literal_cost_snapshot_contract(): void
    {
        $bottle = $this->makeUnit('F-Bottle');
        $pack = $this->makeUnit('F-Pack');

        $created = $this->createProduct([
            'unit_id' => $bottle->id,
            'name' => 'Parity F',
            'purchase_price' => '250',
            'selling_price' => 300,
            'stock' => 0,
            'restock_unit_id' => $pack->id,
            'restock_quantity' => 2,
            'restock_cost' => '3000',
            'product_units' => [
                ['unit_id' => $pack->id, 'conversion_factor' => 12, 'selling_price' => 3500],
            ],
        ]);

        $created->assertJsonPath('purchase_price', '250')
            ->assertJsonPath('stock', 24)
            ->assertJsonPath('product_units.0.purchase_price', '3000');

        $productId = (int) $created->json('id');

        $this->actingAs($this->user)->postJson('/api/v1/inventory/adjustments', [
            'product_id' => $productId,
            'type' => 'in',
            'quantity' => 1,
            'unit_id' => $pack->id,
            'unit_cost' => '3100',
        ])->assertCreated()
            ->assertJsonPath('unit_cost', '258.3333333333')
            ->assertJsonPath('purchase_unit_cost', '3100')
            ->assertJsonPath('total_cost', '3100')
            ->assertJsonPath('product.purchase_price', '258.3333333333');

        $this->actingAs($this->user)->postJson('/api/v1/sales', [
            'payment_method' => 'cash',
            'items' => [['product_id' => $productId, 'unit_id' => $bottle->id, 'quantity' => 3, 'unit_price' => 300]],
        ])->assertCreated()
            ->assertJsonPath('items.0.cost_price', '258.3333333333')
            ->assertJsonPath('items.0.line_total', 900)
            ->assertJsonPath('grand_total', 900);

        $this->actingAs($this->user)->postJson('/api/v1/sales', [
            'payment_method' => 'cash',
            'items' => [['product_id' => $productId, 'unit_id' => $pack->id, 'quantity' => 1]],
        ])->assertCreated()
            ->assertJsonPath('items.0.cost_price', '3100')
            ->assertJsonPath('items.0.unit_price', 3500)
            ->assertJsonPath('grand_total', 3500);

        $this->actingAs($this->user)->putJson('/api/v1/products/'.$productId, [
            'unit_id' => $bottle->id,
            'name' => 'Parity F',
            'purchase_price' => '258.3333333333',
            'selling_price' => 300,
            'is_active' => true,
            'product_units' => [
                ['unit_id' => $pack->id, 'conversion_factor' => 12, 'purchase_price' => null, 'selling_price' => 3500],
            ],
        ])->assertOk()
            ->assertJsonPath('purchase_price', '258.3333333333')
            ->assertJsonPath('product_units.0.unit_id', $pack->id)
            ->assertJsonPath('product_units.0.purchase_price', null);

        $this->actingAs($this->user)->postJson('/api/v1/sales', [
            'payment_method' => 'cash',
            'items' => [['product_id' => $productId, 'unit_id' => $pack->id, 'quantity' => 1]],
        ])->assertCreated()
            ->assertJsonPath('items.0.cost_price', '3099.9999999996')
            ->assertJsonPath('items.0.unit_price', 3500);

        $this->actingAs($this->user)->postJson('/api/v1/inventory/adjustments', [
            'product_id' => $productId,
            'type' => 'out',
            'quantity' => 2,
            'unit_id' => $bottle->id,
        ])->assertCreated()
            ->assertJsonPath('unit_cost', '258.3333333333')
            ->assertJsonPath('purchase_unit_cost', '258.3333333333')
            ->assertJsonPath('purchase_quantity', -2)
            ->assertJsonPath('quantity', -2)
            ->assertJsonPath('total_cost', '-516.67')
            ->assertJsonPath('product.purchase_price', '258.3333333333')
            ->assertJsonPath('product.stock', 7);
    }

    public function test_purchase_return_out_and_sale_void_preserve_prior_cost_snapshots(): void
    {
        [$bottle, $card] = $this->bottleAndCard();

        $created = $this->createProduct([
            'unit_id' => $bottle->id,
            'name' => 'Returns Policy',
            'purchase_price' => '1800',
            'selling_price' => 2500,
            'stock' => 24,
            'restock_unit_id' => $bottle->id,
            'product_units' => [
                ['unit_id' => $card->id, 'conversion_factor' => 6, 'purchase_price' => '10800', 'selling_price' => 12600],
            ],
        ]);

        $productId = (int) $created->json('id');

        $restock = $this->actingAs($this->user)->postJson('/api/v1/inventory/adjustments', [
            'product_id' => $productId,
            'type' => 'in',
            'quantity' => 2,
            'unit_id' => $card->id,
            'unit_cost' => '12600',
        ])->assertCreated();

        $restockId = (int) $restock->json('id');
        $restockTotal = $restock->json('total_cost');
        $this->assertSame('25200', $restockTotal);

        $sale = $this->actingAs($this->user)->postJson('/api/v1/sales', [
            'payment_method' => 'cash',
            'items' => [['product_id' => $productId, 'unit_id' => $card->id, 'quantity' => 1]],
        ])->assertCreated()->assertJsonPath('items.0.cost_price', '12600');

        $out = $this->actingAs($this->user)->postJson('/api/v1/inventory/adjustments', [
            'product_id' => $productId,
            'type' => 'out',
            'quantity' => 1,
            'unit_id' => $card->id,
            'unit_cost' => '9999',
        ])->assertCreated();

        $out->assertJsonPath('type', 'out')
            ->assertJsonPath('quantity', -6)
            ->assertJsonPath('conversion_factor', 6)
            ->assertJsonPath('purchase_quantity', -1)
            ->assertJsonPath('purchase_unit_cost', '9999')
            ->assertJsonPath('unit_cost', '1666.5')
            ->assertJsonPath('total_cost', '-9999')
            ->assertJsonPath('product.purchase_price', '2100')
            ->assertJsonPath('product.stock', 24);

        $this->actingAs($this->user)->deleteJson('/api/v1/sales/'.$sale->json('id'))->assertOk();

        $product = Product::query()->findOrFail($productId);
        $this->assertSame(30, $product->stock);
        $this->assertSame('2100', $product->purchase_price);
        $this->assertSame('12600', $product->productUnits()->where('unit_id', $card->id)->firstOrFail()->purchase_price);

        $restockFresh = StockMovement::query()->findOrFail($restockId)->fresh();
        $this->assertSame('12600', $restockFresh->purchase_unit_cost);
        $this->assertSame('25200', $restockFresh->total_cost);

        $returnMovement = StockMovement::query()->where('product_id', $productId)->where('type', 'return')->latest('id')->firstOrFail();
        $this->assertSame(6, $returnMovement->quantity);
        $this->assertSame('2100', $returnMovement->unit_cost);
        $this->assertSame(6, $returnMovement->purchase_quantity);
        $this->assertSame('2100', $returnMovement->purchase_unit_cost);
        $this->assertSame('12600', $returnMovement->total_cost);
    }

    private function bottleAndCard(): array
    {
        return [$this->makeUnit('Bottle'), $this->makeUnit('Card')];
    }

    private function makeUnit(string $name): Unit
    {
        return Unit::create([
            'name' => $name,
            'base_value' => 1,
            'created_by' => $this->user->id,
            'updated_by' => $this->user->id,
        ]);
    }

    private function createProduct(array $overrides)
    {
        return $this->actingAs($this->user)->postJson('/api/v1/products', array_merge([
            'is_active' => true,
        ], $overrides));
    }
}
