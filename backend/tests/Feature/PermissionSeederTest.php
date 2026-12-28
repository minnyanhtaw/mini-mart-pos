<?php

namespace Tests\Feature;

use App\Models\Category;
use App\Models\Permission;
use App\Models\User;
use Database\Seeders\AdminUserSeeder;
use Database\Seeders\DatabaseSeeder;
use Database\Seeders\PermissionSeeder;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Facades\Hash;
use PHPUnit\Framework\Attributes\Test;
use Tests\TestCase;

class PermissionSeederTest extends TestCase
{
    use RefreshDatabase;

    #[Test]
    public function seeder_keeps_only_permissions_used_by_the_application(): void
    {
        (new PermissionSeeder)->run();

        $slugs = Permission::query()->orderBy('slug')->pluck('slug')->all();

        $this->assertSame([
            'customers.manage',
            'dashboard.view',
            'inventory.manage',
            'pos.use',
            'reports.view',
            'sales.manage',
            'settings.manage',
            'users.manage',
        ], $slugs);
        $this->assertDatabaseMissing('permissions', ['slug' => 'activity.view']);
        $this->assertDatabaseMissing('permissions', ['slug' => 'expenses.manage']);
        foreach (Permission::query()->get() as $permission) {
            $this->assertDoesNotMatchRegularExpression('/[A-Za-z]/', $permission->name);
            $this->assertDoesNotMatchRegularExpression('/[A-Za-z]/', $permission->group);
        }
    }

    #[Test]
    public function seeders_are_idempotent_and_never_overwrite_existing_records(): void
    {
        (new DatabaseSeeder)->run();

        $admin = User::query()->where('email', 'admin@gmail.com')->firstOrFail();
        $admin->forceFill([
            'name' => 'Custom Admin',
            'password' => Hash::make('custom-password'),
        ])->save();
        $admin->permissions()->sync(
            Permission::query()->where('slug', 'pos.use')->pluck('id')
        );

        $category = Category::query()->where('slug', 'foods')->firstOrFail();
        $category->forceFill(['name' => 'Custom Foods', 'is_active' => false])->save();

        (new DatabaseSeeder)->run();
        (new DatabaseSeeder)->run();

        $admin->refresh();
        $this->assertSame('Custom Admin', $admin->name);
        $this->assertTrue(Hash::check('custom-password', $admin->password));
        $this->assertSame(['pos.use'], $admin->permissions()->orderBy('slug')->pluck('slug')->all());
        $category->refresh();
        $this->assertSame('Custom Foods', $category->name);
        $this->assertFalse($category->is_active);
    }

    #[Test]
    public function admin_user_receives_all_permissions_and_permissions_are_per_user(): void
    {
        (new PermissionSeeder)->run();
        (new AdminUserSeeder)->run();

        $admin = User::query()->where('email', 'admin@gmail.com')->firstOrFail();
        $this->assertSame('Admin', $admin->name);
        $this->assertSame(Permission::query()->count(), $admin->permissions()->count());
        $this->assertTrue($admin->hasPermission('users.manage'));

        $cashier = User::factory()->create();
        $cashier->permissions()->sync(
            Permission::query()->whereIn('slug', ['pos.use', 'sales.manage'])->pluck('id')
        );

        $this->assertTrue($cashier->hasPermission('pos.use'));
        $this->assertFalse($cashier->hasPermission('users.manage'));
        $this->assertFalse($cashier->hasPermission('settings.manage'));

        $this->actingAs($cashier)->getJson('/api/v1/users')->assertForbidden();
        $this->actingAs($cashier)->getJson('/api/v1/users/permissions')->assertForbidden();
    }

    #[Test]
    public function user_permissions_can_be_managed_via_api(): void
    {
        (new PermissionSeeder)->run();
        (new AdminUserSeeder)->run();
        $admin = User::query()->where('email', 'admin@gmail.com')->firstOrFail();

        $this->actingAs($admin)->getJson('/api/v1/users/permissions')
            ->assertOk()
            ->assertJsonCount(8, 'data');

        $posPermission = Permission::query()->where('slug', 'pos.use')->firstOrFail();

        $created = $this->actingAs($admin)->postJson('/api/v1/users', [
            'name' => 'ငွေရှင်းသူ',
            'email' => 'cashier@minimart.local',
            'password' => 'password123',
            'permission_ids' => [$posPermission->id],
        ])->assertCreated();

        $userId = $created->json('id');
        $this->assertSame(['pos.use'], $created->json('permissions.*.slug'));

        $salesPermission = Permission::query()->where('slug', 'sales.manage')->firstOrFail();
        $this->actingAs($admin)->putJson('/api/v1/users/'.$userId, [
            'name' => 'ငွေရှင်းသူ',
            'email' => 'cashier@minimart.local',
            'permission_ids' => [$posPermission->id, $salesPermission->id],
        ])->assertOk()->assertJsonCount(2, 'permissions');

        $this->actingAs($admin)->getJson('/api/v1/users?permission=pos.use')
            ->assertOk()
            ->assertJsonFragment(['email' => 'cashier@minimart.local']);
    }
}
