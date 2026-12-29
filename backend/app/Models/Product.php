<?php

namespace App\Models;

use App\Models\Casts\DecimalCost;
use App\Models\Concerns\HasAuditUsers;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Database\Eloquent\Relations\BelongsTo;
use Illuminate\Database\Eloquent\Relations\HasMany;
use Illuminate\Support\Facades\Storage;

class Product extends Model
{
    use HasAuditUsers;

    protected $fillable = [
        'created_by', 'updated_by', 'category_id', 'brand_id', 'unit_id', 'name', 'sku', 'barcode', 'image_path',
        'purchase_price', 'selling_price', 'wholesale_price', 'stock', 'min_stock', 'is_active',
    ];

    protected $appends = ['image_url'];

    protected function casts(): array
    {
        return [
            'purchase_price' => DecimalCost::class,
            'selling_price' => 'integer',
            'wholesale_price' => 'integer',
            'stock' => 'integer',
            'min_stock' => 'integer',
            'is_active' => 'boolean',
        ];
    }

    public function getImageUrlAttribute(): ?string
    {
        if (! $this->image_path) {
            return null;
        }

        $default = config('filesystems.default');
        $config = config('filesystems.disks.'.$default);

        if (($config['driver'] ?? null) === 's3') {
            try {
                return Storage::disk($default === 'silo' ? 'silo_public' : $default)
                    ->temporaryUrl($this->image_path, now()->addHours(24));
            } catch (\Throwable) {
                return null;
            }
        }

        if (! empty($config['url'])) {
            return rtrim((string) $config['url'], '/').'/'.ltrim($this->image_path, '/');
        }

        return null;
    }

    public function category(): BelongsTo
    {
        return $this->belongsTo(Category::class);
    }

    public function brand(): BelongsTo
    {
        return $this->belongsTo(Brand::class);
    }

    public function unit(): BelongsTo
    {
        return $this->belongsTo(Unit::class);
    }

    public function productUnits(): HasMany
    {
        return $this->hasMany(ProductUnit::class)->orderBy('id');
    }

    public function barcodes(): HasMany
    {
        return $this->hasMany(ProductBarcode::class);
    }

    public function stockMovements(): HasMany
    {
        return $this->hasMany(StockMovement::class);
    }

    /**
     * @return array<int, int> Map of unit ID to quantity of base units in one of that unit.
     */
    public function unitConversionFactors(): array
    {
        $factors = [(int) $this->unit_id => 1];
        $cumulative = 1;

        foreach ($this->productUnits->sortBy('id') as $row) {
            $cumulative *= (int) $row->conversion_factor;
            $factors[(int) $row->unit_id] = $cumulative;
        }

        return $factors;
    }
}
