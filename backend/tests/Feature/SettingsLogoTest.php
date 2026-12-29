<?php

namespace Tests\Feature;

use App\Models\Permission;
use App\Models\User;
use Database\Seeders\PermissionSeeder;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Http\UploadedFile;
use Illuminate\Support\Facades\Storage;
use Tests\TestCase;

class SettingsLogoTest extends TestCase
{
    use RefreshDatabase;

    private function settingsUser(): User
    {
        $this->seed(PermissionSeeder::class);
        $user = User::factory()->create();
        $user->permissions()->attach(Permission::query()->where('slug', 'settings.manage')->firstOrFail()->id);

        return $user;
    }

    public function test_shop_logo_can_be_uploaded_exposed_in_receipt_settings_and_deleted(): void
    {
        Storage::fake('local');
        config(['filesystems.default' => 'local']);
        $user = $this->settingsUser();

        $this->actingAs($user)->getJson('/api/v1/settings/receipt')
            ->assertOk()
            ->assertJsonPath('data.shop_logo', null)
            ->assertJsonPath('data.shop_logo_url', null);

        $first = $this->actingAs($user)->post('/api/v1/settings/logo', [
            'logo' => UploadedFile::fake()->image('logo.png', 200, 80)->size(100),
        ], ['Accept' => 'application/json'])->assertOk();

        $firstPath = $first->json('data.shop_logo');
        $this->assertIsString($firstPath);
        $this->assertStringStartsWith('settings/', $firstPath);
        Storage::disk('local')->assertExists($firstPath);
        $this->assertNotEmpty($first->json('data.shop_logo_url'));

        $this->actingAs($user)->getJson('/api/v1/settings/receipt')
            ->assertOk()
            ->assertJsonPath('data.shop_logo', $firstPath);

        $second = $this->actingAs($user)->post('/api/v1/settings/logo', [
            'logo' => UploadedFile::fake()->image('logo2.jpg', 100, 100),
        ], ['Accept' => 'application/json'])->assertOk();

        $secondPath = $second->json('data.shop_logo');
        $this->assertNotSame($firstPath, $secondPath);
        Storage::disk('local')->assertMissing($firstPath);
        Storage::disk('local')->assertExists($secondPath);

        $this->actingAs($user)->deleteJson('/api/v1/settings/logo')
            ->assertOk()
            ->assertJsonPath('data.shop_logo', null)
            ->assertJsonPath('data.shop_logo_url', null);

        Storage::disk('local')->assertMissing($secondPath);
    }

    public function test_logo_upload_requires_permission_and_valid_image(): void
    {
        Storage::fake('local');
        config(['filesystems.default' => 'local']);
        $user = User::factory()->create();

        $this->actingAs($user)->post('/api/v1/settings/logo', [
            'logo' => UploadedFile::fake()->image('logo.png'),
        ], ['Accept' => 'application/json'])->assertForbidden();

        $manager = $this->settingsUser();
        $this->actingAs($manager)->post('/api/v1/settings/logo', [
            'logo' => UploadedFile::fake()->create('notes.txt', 10, 'text/plain'),
        ], ['Accept' => 'application/json'])->assertStatus(422)->assertJsonValidationErrors('logo');
    }
}
