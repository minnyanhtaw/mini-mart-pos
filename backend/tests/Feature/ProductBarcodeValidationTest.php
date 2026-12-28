<?php

namespace Tests\Feature;

use App\Models\Unit;
use App\Models\User;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

class ProductBarcodeValidationTest extends TestCase
{
    use RefreshDatabase;

    public function test_barcode_validation_returns_exact_laravel_messages(): void
    {
        $user = User::factory()->create();
        $unit = Unit::create(['name' => 'ပုလင်း', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $secondUnit = Unit::create(['name' => 'အထုပ်', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);
        $base = [
            'unit_id' => $unit->id,
            'name' => 'Barcode Test Item',
            'purchase_price' => 100,
            'selling_price' => 200,
        ];

        $this->actingAs($user)->postJson('/api/v1/products', $base)->assertCreated();

        $invalid = $this->actingAs($user)->postJson('/api/v1/products', [
            ...$base,
            'barcode' => str_repeat('B', 101),
        ]);
        $invalid->assertStatus(422)
            ->assertJsonPath('message', 'The barcode field must not be greater than 100 characters.')
            ->assertJsonPath('errors.barcode.0', 'The barcode field must not be greater than 100 characters.');

        $this->actingAs($user)->postJson('/api/v1/products', [
            ...$base,
            'barcode' => 'BC-DUP-001',
        ])->assertCreated();

        $duplicate = $this->actingAs($user)->postJson('/api/v1/products', [
            ...$base,
            'barcode' => 'BC-DUP-001',
        ]);
        $duplicate->assertStatus(422)
            ->assertJsonPath('message', 'The barcode has already been taken.')
            ->assertJsonPath('errors.barcode.0', 'The barcode has already been taken.');

        $this->actingAs($user)->postJson('/api/v1/products', [
            ...$base,
            'barcodes' => ['SECONDARY-BC-001'],
        ])->assertCreated();

        $secondary = $this->actingAs($user)->postJson('/api/v1/products', [
            ...$base,
            'product_units' => [[
                'unit_id' => $secondUnit->id,
                'conversion_factor' => 1,
                'barcode' => 'SECONDARY-BC-001',
            ]],
        ]);
        $secondary->assertStatus(422)
            ->assertJsonPath('message', 'ဘားကုဒ် အခြား ပစ္စည်းတွင် အသုံးပြုထားပါသည်')
            ->assertJsonPath('errors.barcode.0', 'ဘားကုဒ် အခြား ပစ္စည်းတွင် အသုံးပြုထားပါသည်');

        $missingFields = $this->actingAs($user)->postJson('/api/v1/products', [
            ...$base,
            'name' => '',
            'product_units' => [['unit_id' => $secondUnit->id, 'conversion_factor' => null]],
        ]);
        $missingFields->assertStatus(422)
            ->assertJsonPath('message', 'The name field is required. (and 1 more error)')
            ->assertJsonPath('errors.name.0', 'The name field is required.');
        $this->assertSame(
            'The product_units.0.conversion_factor field is required.',
            $missingFields->json('errors')['product_units.0.conversion_factor'][0]
        );
    }
}
