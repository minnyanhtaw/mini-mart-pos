<?php

namespace Database\Seeders;

use App\Models\Category;
use Illuminate\Database\Seeder;

class DatabaseSeeder extends Seeder
{
    public function run(): void
    {
        $this->call([
            PermissionSeeder::class,
            AdminUserSeeder::class,
        ]);

        foreach ([
            'foods' => 'စားသောက်ကုန်',
            'beverages' => 'အချိုရည်',
        ] as $slug => $name) {
            Category::query()->updateOrCreate(['slug' => $slug], ['name' => $name, 'is_active' => true]);
        }
    }
}
