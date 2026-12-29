<?php

namespace App\Models;

use App\Models\Casts\DecimalCost;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Database\Eloquent\Relations\BelongsTo;

class StockMovement extends Model
{
    protected $fillable = [
        'product_id', 'unit_id', 'user_id', 'type', 'quantity', 'unit_cost',
        'conversion_factor', 'purchase_quantity', 'purchase_unit_cost', 'total_cost',
        'reference_type', 'reference_id', 'note',
    ];

    protected function casts(): array
    {
        return [
            'quantity' => 'integer',
            'unit_cost' => DecimalCost::class,
            'conversion_factor' => 'integer',
            'purchase_quantity' => 'integer',
            'purchase_unit_cost' => DecimalCost::class,
            'total_cost' => DecimalCost::class.':2',
        ];
    }

    public function product(): BelongsTo
    {
        return $this->belongsTo(Product::class);
    }

    public function user(): BelongsTo
    {
        return $this->belongsTo(User::class);
    }

    public function unit(): BelongsTo
    {
        return $this->belongsTo(Unit::class);
    }
}
