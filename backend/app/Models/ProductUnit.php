<?php

namespace App\Models;

use App\Models\Casts\DecimalCost;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Database\Eloquent\Relations\BelongsTo;

class ProductUnit extends Model
{
    protected $fillable = [
        'product_id', 'unit_id', 'conversion_factor', 'purchase_price', 'selling_price', 'wholesale_price', 'is_purchase_unit', 'is_sale_unit',
    ];

    protected function casts(): array
    {
        return [
            'conversion_factor' => 'integer',
            'purchase_price' => DecimalCost::class,
            'selling_price' => 'integer',
            'wholesale_price' => 'integer',
            'is_purchase_unit' => 'boolean',
            'is_sale_unit' => 'boolean',
        ];
    }

    public function product(): BelongsTo
    {
        return $this->belongsTo(Product::class);
    }

    public function unit(): BelongsTo
    {
        return $this->belongsTo(Unit::class);
    }
}
