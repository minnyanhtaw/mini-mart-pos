<?php

namespace Database\Seeders;

use App\Models\Permission;
use App\Models\User;
use Illuminate\Database\Seeder;
use Illuminate\Support\Facades\Hash;

class AdminUserSeeder extends Seeder
{
    public function run(): void
    {
        $admin = User::query()->updateOrCreate(
            ['email' => 'admin@minimart.local'],
            ['name' => 'စီမံအုပ်ချုပ်သူ', 'password' => Hash::make('password'), 'phone' => null, 'is_active' => true]
        );
        $admin->permissions()->sync(Permission::query()->pluck('id'));
    }
}
