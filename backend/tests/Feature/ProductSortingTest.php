<?php

namespace Tests\Feature;

use App\Models\Category;
use App\Models\Product;
use App\Models\Unit;
use App\Models\User;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

class ProductSortingTest extends TestCase
{
    use RefreshDatabase;

    public function test_default_product_and_inventory_lists_use_created_at_desc_id_desc(): void
    {
        $user = User::factory()->create();
        $unit = Unit::create(['name' => 'Bottle', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $category = Category::create(['name' => 'Drinks', 'slug' => 'drinks', 'is_active' => true, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $otherCategory = Category::create(['name' => 'Snacks', 'slug' => 'snacks', 'is_active' => true, 'created_by' => $user->id, 'updated_by' => $user->id]);

        $specs = [
            ['Alpha', 'SORT1', '990000000001', '2026-01-01 10:00:00', $category->id],
            ['Beta', 'SORT2', '990000000002', '2026-01-02 10:00:00', $category->id],
            ['Gamma', 'SORT3', '990000000003', '2026-01-03 10:00:00', $otherCategory->id],
            ['TieOne', 'SORT4', '990000000004', '2026-01-03 10:00:00', $category->id],
            ['TieTwo', 'SORT5', '990000000005', '2026-01-03 10:00:00', $category->id],
        ];

        $ids = [];
        foreach ($specs as [$name, $sku, $barcode, $createdAt, $categoryId]) {
            $product = Product::create([
                'unit_id' => $unit->id,
                'category_id' => $categoryId,
                'name' => $name,
                'sku' => $sku,
                'barcode' => $barcode,
                'purchase_price' => 100,
                'selling_price' => 200,
                'stock' => 10,
                'is_active' => true,
                'created_by' => $user->id,
                'updated_by' => $user->id,
            ]);
            $product->forceFill(['created_at' => $createdAt])->saveQuietly();
            $ids[] = $product->id;
        }

        $expected = [$ids[4], $ids[3], $ids[2], $ids[1], $ids[0]];

        foreach (['/api/v1/products', '/api/v1/inventory'] as $path) {
            $response = $this->actingAs($user)->getJson($path);
            $response->assertOk()->assertJsonCount(5, 'data');
            $this->assertSame($expected, array_map(fn (array $row): int => $row['id'], $response->json('data')));
        }

        $pageOne = $this->actingAs($user)->getJson('/api/v1/products?page=1&per_page=2');
        $pageOne->assertOk()->assertJsonCount(2, 'data');
        $this->assertSame(array_slice($expected, 0, 2), array_map(fn (array $row): int => $row['id'], $pageOne->json('data')));

        $pageTwo = $this->actingAs($user)->getJson('/api/v1/products?page=2&per_page=2');
        $pageTwo->assertOk()->assertJsonCount(2, 'data');
        $this->assertSame(array_slice($expected, 2, 2), array_map(fn (array $row): int => $row['id'], $pageTwo->json('data')));

        $filtered = $this->actingAs($user)->getJson("/api/v1/products?category_id={$category->id}&search=SORT");
        $filtered->assertOk();
        $this->assertSame(
            [$ids[4], $ids[3], $ids[1], $ids[0]],
            array_map(fn (array $row): int => $row['id'], $filtered->json('data'))
        );

        $nameAsc = $this->actingAs($user)->getJson('/api/v1/products?sort=name&dir=asc');
        $nameAsc->assertOk();
        $this->assertSame(['Alpha', 'Beta', 'Gamma', 'TieOne', 'TieTwo'], array_map(fn (array $row): string => $row['name'], $nameAsc->json('data')));

        $inventoryNameAsc = $this->actingAs($user)->getJson('/api/v1/inventory?sort=name&dir=asc');
        $inventoryNameAsc->assertOk();
        $this->assertSame(['Alpha', 'Beta', 'Gamma', 'TieOne', 'TieTwo'], array_map(fn (array $row): string => $row['name'], $inventoryNameAsc->json('data')));

        $this->actingAs($user)->putJson("/api/v1/products/{$ids[0]}", [
            'unit_id' => $unit->id,
            'category_id' => $category->id,
            'name' => 'Alpha Edited',
            'purchase_price' => 100,
            'selling_price' => 250,
            'stock' => 20,
            'is_active' => true,
        ])->assertOk();

        $afterEdit = $this->actingAs($user)->getJson('/api/v1/products');
        $this->assertSame($expected, array_map(fn (array $row): int => $row['id'], $afterEdit->json('data')));
    }
}
