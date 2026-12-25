<?php

namespace App\Models;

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
            'purchase_price' => 'integer',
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

        $disk = Storage::disk(config('filesystems.default'));
        $config = config('filesystems.disks.'.config('filesystems.default'));

        if (config('filesystems.default') === 'silo' && ($config['driver'] ?? null) === 's3') {
            try {
                return Storage::disk('silo_public')->temporaryUrl($this->image_path, now()->addHours(24));
            } catch (\Throwable) {
            }
        }

        if (! empty($config['url'])) {
            $url = rtrim($config['url'], '/');
            $bucket = $config['bucket'] ?? null;

            if (($config['driver'] ?? null) === 's3' && $bucket && ! str_contains($url, '/'.$bucket)) {
                $url .= '/'.$bucket;
            }

            return $url.'/'.ltrim($this->image_path, '/');
        }

        if (config('filesystems.default') === 'silo') {
            $endpoint = rtrim((string) ($config['endpoint'] ?? ''), '/');
            $bucket = $config['bucket'] ?? '';
            if ($endpoint && $bucket) {
                return $endpoint.'/'.$bucket.'/'.ltrim($this->image_path, '/');
            }
        }

        return $this->image_path;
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
