<?php

namespace Database\Seeders;

use App\Models\Permission;
use Illuminate\Database\Seeder;

class PermissionSeeder extends Seeder
{
    public function run(): void
    {
        $permissions = [
            ['name' => 'ပင်မစာမျက်နှာ ကြည့်ရှုရန်', 'slug' => 'dashboard.view', 'group' => 'ပင်မစာမျက်နှာ'],
            ['name' => 'ရောင်းချမှု သုံးရန်', 'slug' => 'pos.use', 'group' => 'ရောင်းချမှု'],
            ['name' => 'ရောင်းအားများ စီမံရန်', 'slug' => 'sales.manage', 'group' => 'ရောင်းချမှု'],
            ['name' => 'ဖောက်သည်များ စီမံရန်', 'slug' => 'customers.manage', 'group' => 'ဖောက်သည်'],
            ['name' => 'လက်ကျန်စာရင်း စီမံရန်', 'slug' => 'inventory.manage', 'group' => 'လက်ကျန်စာရင်း'],
            ['name' => 'အစီရင်ခံစာများ ကြည့်ရှုရန်', 'slug' => 'reports.view', 'group' => 'အစီရင်ခံစာ'],
            ['name' => 'အသုံးပြုသူများ စီမံရန်', 'slug' => 'users.manage', 'group' => 'စီမံခန့်ခွဲမှု'],
            ['name' => 'ဆက်တင်များ စီမံရန်', 'slug' => 'settings.manage', 'group' => 'စီမံခန့်ခွဲမှု'],
        ];

        foreach ($permissions as $permission) {
            Permission::query()->updateOrCreate(['slug' => $permission['slug']], $permission);
        }

        Permission::query()->whereNotIn('slug', array_column($permissions, 'slug'))->delete();
    }
}
