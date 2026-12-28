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
        $admin = User::query()->firstOrCreate(
            ['email' => 'admin@gmail.com'],
            ['name' => 'Admin', 'password' => Hash::make('asdffdsa'), 'phone' => null, 'is_active' => true]
        );
        if ($admin->wasRecentlyCreated) {
            $admin->permissions()->syncWithoutDetaching(Permission::query()->pluck('id'));
        }
    }
}
