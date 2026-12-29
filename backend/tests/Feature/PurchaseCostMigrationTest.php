<?php

namespace Tests\Feature;

use Illuminate\Support\Facades\DB;
use Tests\TestCase;

class PurchaseCostMigrationTest extends TestCase
{
    public function test_legacy_integer_costs_are_backfilled_non_destructively_into_decimal_columns_and_snapshots(): void
    {
        $databasePath = sys_get_temp_dir().'/mini-mart-legacy-'.bin2hex(random_bytes(6)).'.sqlite';
        touch($databasePath);

        $originalDefault = config('database.default');

        try {
            config([
                'database.connections.legacy_test' => [
                    'driver' => 'sqlite',
                    'database' => $databasePath,
                    'prefix' => '',
                    'foreign_key_constraints' => true,
                ],
                'database.default' => 'legacy_test',
            ]);
            DB::purge('legacy_test');
            DB::setDefaultConnection('legacy_test');

            $connection = DB::connection('legacy_test');
            $this->assertSame(1, (int) $connection->select('PRAGMA foreign_keys')[0]->foreign_keys);

            $newMigrationSuffix = '2026_12_29_170520_convert_purchase_costs_to_decimal.php';
            $legacyMigrationFiles = glob(database_path('migrations/*.php')) ?: [];
            sort($legacyMigrationFiles, SORT_STRING);

            foreach ($legacyMigrationFiles as $file) {
                if (basename($file) === $newMigrationSuffix) {
                    continue;
                }
                (require $file)->up();
            }

            $now = now();
            $connection->table('users')->insert([
                'id' => 1,
                'name' => 'Legacy User',
                'email' => 'legacy@example.com',
                'password' => 'password',
                'is_active' => 1,
                'created_at' => $now,
                'updated_at' => $now,
            ]);

            $bottleId = $connection->table('units')->insertGetId(['name' => 'Bottle', 'base_value' => 1, 'is_active' => 1, 'created_at' => $now, 'updated_at' => $now]);
            $cardId = $connection->table('units')->insertGetId(['name' => 'Card', 'base_value' => 6, 'is_active' => 1, 'created_at' => $now, 'updated_at' => $now]);
            $boxId = $connection->table('units')->insertGetId(['name' => 'Box', 'base_value' => 60, 'is_active' => 1, 'created_at' => $now, 'updated_at' => $now]);

            $productAId = $connection->table('products')->insertGetId([
                'unit_id' => $bottleId,
                'name' => 'Legacy Water',
                'sku' => 'LEGACY-A',
                'purchase_price' => 833,
                'selling_price' => 1000,
                'wholesale_price' => 950,
                'stock' => 24,
                'is_active' => 1,
                'created_at' => $now,
                'updated_at' => $now,
            ]);

            $productBId = $connection->table('products')->insertGetId([
                'unit_id' => $bottleId,
                'name' => 'Zero Cost',
                'sku' => 'LEGACY-B',
                'purchase_price' => 0,
                'selling_price' => 300,
                'stock' => 5,
                'is_active' => 1,
                'created_at' => $now,
                'updated_at' => $now,
            ]);

            $connection->table('product_units')->insert([
                ['product_id' => $productAId, 'unit_id' => $cardId, 'conversion_factor' => 6, 'purchase_price' => 5000, 'selling_price' => 10000, 'created_at' => $now, 'updated_at' => $now],
                ['product_id' => $productAId, 'unit_id' => $boxId, 'conversion_factor' => 10, 'purchase_price' => null, 'selling_price' => 1100, 'created_at' => $now, 'updated_at' => $now],
            ]);

            $saleId = $connection->table('sales')->insertGetId([
                'invoice_no' => 'INV-LEGACY-1',
                'user_id' => 1,
                'status' => 'completed',
                'subtotal' => 2000,
                'grand_total' => 2000,
                'created_at' => $now,
                'updated_at' => $now,
            ]);

            $connection->table('sale_items')->insert([
                'sale_id' => $saleId,
                'product_id' => $productAId,
                'unit_id' => $bottleId,
                'quantity' => 2,
                'unit_price' => 1000,
                'cost_price' => 833,
                'discount_amount' => 0,
                'line_total' => 2000,
                'created_at' => $now,
                'updated_at' => $now,
            ]);

            $movementSeed = [
                ['type' => 'opening', 'unit_id' => $bottleId, 'quantity' => 24, 'unit_cost' => 833],
                ['type' => 'in', 'unit_id' => $cardId, 'quantity' => 12, 'unit_cost' => 833],
                ['type' => 'sale', 'unit_id' => null, 'quantity' => -2, 'unit_cost' => 833],
                ['type' => 'out', 'unit_id' => $boxId, 'quantity' => -120, 'unit_cost' => 833],
                ['type' => 'adjust', 'unit_id' => $bottleId, 'quantity' => -1, 'unit_cost' => null],
            ];

            foreach ($movementSeed as $row) {
                $connection->table('stock_movements')->insert(array_merge($row, [
                    'product_id' => $productAId,
                    'user_id' => 1,
                    'created_at' => $now,
                    'updated_at' => $now,
                ]));
            }

            $connection->table('stock_movements')->insert([
                'product_id' => $productBId,
                'user_id' => 1,
                'type' => 'in',
                'unit_id' => $bottleId,
                'quantity' => 5,
                'unit_cost' => 0,
                'created_at' => $now,
                'updated_at' => $now,
            ]);

            $countsBefore = [
                'users' => $connection->table('users')->count(),
                'products' => $connection->table('products')->count(),
                'product_units' => $connection->table('product_units')->count(),
                'sales' => $connection->table('sales')->count(),
                'sale_items' => $connection->table('sale_items')->count(),
                'stock_movements' => $connection->table('stock_movements')->count(),
            ];

            (include database_path('migrations/'.$newMigrationSuffix))->up();

            foreach ($countsBefore as $table => $count) {
                $this->assertSame($count, $connection->table($table)->count(), "Row count changed for {$table}");
            }

            $columns = collect($connection->select("PRAGMA table_info('products')"))->keyBy('name');
            $this->assertStringStartsWith('varchar', strtolower($columns['purchase_price']->type));

            $movementColumns = collect($connection->select("PRAGMA table_info('stock_movements')"))->keyBy('name');
            foreach (['unit_cost', 'purchase_unit_cost', 'total_cost'] as $column) {
                $this->assertStringStartsWith('varchar', strtolower($movementColumns[$column]->type));
            }

            $productA = $connection->table('products')->where('id', $productAId)->first();
            $this->assertSame('833', (string) $productA->purchase_price);
            $this->assertSame(1000, (int) $productA->selling_price);
            $this->assertSame(24, (int) $productA->stock);
            $this->assertSame('LEGACY-A', $productA->sku);
            $this->assertSame('0', (string) $connection->table('products')->where('id', $productBId)->value('purchase_price'));

            $productUnits = $connection->table('product_units')->orderBy('id')->get();
            $this->assertSame('5000', (string) $productUnits[0]->purchase_price);
            $this->assertSame(6, (int) $productUnits[0]->conversion_factor);
            $this->assertNull($productUnits[1]->purchase_price);
            $this->assertSame(10, (int) $productUnits[1]->conversion_factor);

            $saleItem = $connection->table('sale_items')->first();
            $this->assertSame('833', (string) $saleItem->cost_price);
            $this->assertSame(2000, (int) $saleItem->line_total);

            $movements = $connection->table('stock_movements')->orderBy('id')->get()->keyBy('id');
            $rows = array_values($movements->all());

            $expected = [
                [1, 24, '833', '833', '19992'],
                [6, 2, '833', '4998', '9996'],
                [1, -2, '833', '833', '-1666'],
                [60, -2, '833', '49980', '-99960'],
                [1, -1, null, null, null],
                [1, 5, '0', '0', '0'],
            ];

            foreach ($expected as $index => [$conversion, $purchaseQuantity, $unitCost, $purchaseUnitCost, $totalCost]) {
                $row = $rows[$index];
                $this->assertSame($conversion, (int) $row->conversion_factor, "conversion_factor row {$index}");
                $this->assertSame($purchaseQuantity, (int) $row->purchase_quantity, "purchase_quantity row {$index}");
                $this->assertSame($unitCost, $row->unit_cost === null ? null : (string) $row->unit_cost, "unit_cost row {$index}");
                $this->assertSame($purchaseUnitCost, $row->purchase_unit_cost === null ? null : (string) $row->purchase_unit_cost, "purchase_unit_cost row {$index}");
                $this->assertSame($totalCost, $row->total_cost === null ? null : (string) $row->total_cost, "total_cost row {$index}");
            }

            $this->assertCount(0, $connection->select('PRAGMA foreign_key_check'));
            $this->assertSame(1, (int) $connection->select('PRAGMA foreign_keys')[0]->foreign_keys);

            (include database_path('migrations/'.$newMigrationSuffix))->down();

            $revertedMovementColumns = collect($connection->select("PRAGMA table_info('stock_movements')"))->keyBy('name');
            $this->assertArrayNotHasKey('purchase_unit_cost', $revertedMovementColumns);
            $this->assertArrayNotHasKey('total_cost', $revertedMovementColumns);
            $this->assertStringContainsString('int', strtolower($revertedMovementColumns['unit_cost']->type));
            $this->assertCount(0, $connection->select('PRAGMA foreign_key_check'));
        } finally {
            DB::purge('legacy_test');
            DB::setDefaultConnection($originalDefault);
            config(['database.default' => $originalDefault]);
            if (is_file($databasePath)) {
                unlink($databasePath);
            }
        }
    }
}
