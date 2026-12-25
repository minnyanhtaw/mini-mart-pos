<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Support\Facades\DB;

return new class extends Migration
{
    public function up(): void
    {
        $products = DB::table('products')->select('id', 'unit_id')->get();
        foreach ($products as $product) {
            $previousCumulative = 1;
            $rows = DB::table('product_units')
                ->where('product_id', $product->id)
                ->orderBy('id')
                ->get();

            foreach ($rows as $row) {
                $cumulative = max(1, (int) $row->conversion_factor);
                $step = max(1, intdiv($cumulative, $previousCumulative));
                if ($step !== $cumulative) {
                    DB::table('product_units')->where('id', $row->id)->update(['conversion_factor' => $step]);
                }
                $previousCumulative = $step * $previousCumulative;
            }
        }
    }

    public function down(): void
    {
        $products = DB::table('products')->select('id')->get();
        foreach ($products as $product) {
            $cumulative = 1;
            $rows = DB::table('product_units')
                ->where('product_id', $product->id)
                ->orderBy('id')
                ->get();

            foreach ($rows as $row) {
                $cumulative *= max(1, (int) $row->conversion_factor);
                if ($cumulative !== (int) $row->conversion_factor) {
                    DB::table('product_units')->where('id', $row->id)->update(['conversion_factor' => $cumulative]);
                }
            }
        }
    }
};
