<?php

use Brick\Math\BigDecimal;
use Brick\Math\RoundingMode;
use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        $isSqlite = DB::getDriverName() === 'sqlite';

        Schema::table('products', function (Blueprint $table) use ($isSqlite) {
            if ($isSqlite) {
                $table->string('purchase_price', 40)->default('0')->change();
            } else {
                $table->decimal('purchase_price', 24, 10)->default(0)->change();
            }
        });

        Schema::table('product_units', function (Blueprint $table) use ($isSqlite) {
            if ($isSqlite) {
                $table->string('purchase_price', 40)->nullable()->change();
            } else {
                $table->decimal('purchase_price', 24, 10)->nullable()->change();
            }
        });

        Schema::table('sale_items', function (Blueprint $table) use ($isSqlite) {
            if ($isSqlite) {
                $table->string('cost_price', 40)->default('0')->change();
            } else {
                $table->decimal('cost_price', 24, 10)->default(0)->change();
            }
        });

        Schema::table('stock_movements', function (Blueprint $table) use ($isSqlite) {
            if ($isSqlite) {
                $table->string('unit_cost', 40)->nullable()->change();
            } else {
                $table->decimal('unit_cost', 24, 10)->nullable()->change();
            }
            $table->integer('conversion_factor')->nullable()->after('unit_cost');
            $table->integer('purchase_quantity')->nullable()->after('conversion_factor');
            if ($isSqlite) {
                $table->string('purchase_unit_cost', 40)->nullable()->after('purchase_quantity');
                $table->string('total_cost', 40)->nullable()->after('purchase_unit_cost');
            } else {
                $table->decimal('purchase_unit_cost', 24, 10)->nullable()->after('purchase_quantity');
                $table->decimal('total_cost', 24, 2)->nullable()->after('purchase_unit_cost');
            }
        });

        DB::transaction(function () {
            DB::table('products')->select('id', 'purchase_price')->chunkById(500, function ($rows) {
                foreach ($rows as $row) {
                    DB::table('products')->where('id', $row->id)->update([
                        'purchase_price' => $this->quantCost($row->purchase_price ?? '0'),
                    ]);
                }
            });

            DB::table('product_units')->select('id', 'purchase_price')->whereNotNull('purchase_price')->chunkById(500, function ($rows) {
                foreach ($rows as $row) {
                    DB::table('product_units')->where('id', $row->id)->update([
                        'purchase_price' => $this->quantCost($row->purchase_price),
                    ]);
                }
            });

            DB::table('sale_items')->select('id', 'cost_price')->chunkById(500, function ($rows) {
                foreach ($rows as $row) {
                    DB::table('sale_items')->where('id', $row->id)->update([
                        'cost_price' => $this->quantCost($row->cost_price ?? '0'),
                    ]);
                }
            });

            $baseUnitIds = DB::table('products')->pluck('unit_id', 'id');
            $unitRowsByProduct = DB::table('product_units')
                ->select('product_id', 'unit_id', 'conversion_factor')
                ->orderBy('id')
                ->get()
                ->groupBy('product_id');

            DB::table('stock_movements')
                ->select('id', 'product_id', 'unit_id', 'type', 'quantity', 'unit_cost')
                ->chunkById(500, function ($movements) use ($baseUnitIds, $unitRowsByProduct) {
                    foreach ($movements as $movement) {
                        $isSale = $movement->type === 'sale';
                        $unitId = $movement->unit_id !== null ? (int) $movement->unit_id : null;
                        $baseUnitId = (int) ($baseUnitIds[$movement->product_id] ?? 0);
                        $conversion = 1;

                        if (! $isSale && $unitId !== null && $unitId !== $baseUnitId) {
                            $cumulative = 1;
                            foreach ($unitRowsByProduct[$movement->product_id] ?? [] as $row) {
                                $cumulative *= max(1, (int) $row->conversion_factor);
                                if ((int) $row->unit_id === $unitId) {
                                    $conversion = max(1, $cumulative);
                                    break;
                                }
                            }
                        }

                        $quantity = (int) $movement->quantity;
                        $unitCost = $movement->unit_cost !== null ? $this->quantCost($movement->unit_cost) : null;
                        $entryQuantity = $isSale
                            ? $quantity
                            : BigDecimal::of($quantity)->dividedBy((string) max(1, $conversion), 0, RoundingMode::HalfUp)->toInt();
                        $purchaseUnitCost = $unitCost === null
                            ? null
                            : ($isSale ? $unitCost : $this->quantCost($this->toBigDecimal($unitCost)->multipliedBy($conversion)));
                        $totalCost = $purchaseUnitCost === null
                            ? null
                            : $this->money($this->toBigDecimal($purchaseUnitCost)->multipliedBy($entryQuantity));

                        DB::table('stock_movements')->where('id', $movement->id)->update([
                            'unit_cost' => $unitCost,
                            'conversion_factor' => $isSale ? 1 : $conversion,
                            'purchase_quantity' => $entryQuantity,
                            'purchase_unit_cost' => $purchaseUnitCost,
                            'total_cost' => $totalCost,
                        ]);
                    }
                });
        });
    }

    public function down(): void
    {
        Schema::table('stock_movements', function (Blueprint $table) {
            $table->dropColumn(['conversion_factor', 'purchase_quantity', 'purchase_unit_cost', 'total_cost']);
        });

        Schema::table('products', function (Blueprint $table) {
            $table->unsignedInteger('purchase_price')->default(0)->change();
        });

        Schema::table('product_units', function (Blueprint $table) {
            $table->unsignedInteger('purchase_price')->nullable()->change();
        });

        Schema::table('sale_items', function (Blueprint $table) {
            $table->unsignedInteger('cost_price')->default(0)->change();
        });

        Schema::table('stock_movements', function (Blueprint $table) {
            $table->unsignedInteger('unit_cost')->nullable()->change();
        });
    }

    private function toBigDecimal(int|float|string $value): BigDecimal
    {
        if (is_float($value)) {
            return BigDecimal::of(number_format($value, 10, '.', ''));
        }

        return BigDecimal::of((string) $value);
    }

    private function quantCost(int|float|string|BigDecimal $value): string
    {
        $decimal = $value instanceof BigDecimal ? $value : $this->toBigDecimal($value);

        return $this->canonical($decimal->toScale(10, RoundingMode::HalfUp));
    }

    private function money(BigDecimal $value): string
    {
        return $this->canonical($value->toScale(2, RoundingMode::HalfUp));
    }

    private function canonical(BigDecimal $decimal): string
    {
        $plain = $decimal->toString();
        if (str_contains($plain, '.')) {
            $plain = rtrim(rtrim($plain, '0'), '.');
        }

        return $plain === '' || $plain === '-0' ? '0' : $plain;
    }
};
