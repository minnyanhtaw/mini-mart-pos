<?php

namespace App\Models;

use App\Models\Concerns\HasAuditUsers;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Database\Eloquent\Relations\BelongsTo;
use Illuminate\Database\Eloquent\Relations\HasMany;

class Unit extends Model
{
    use HasAuditUsers;

    protected $fillable = ['created_by', 'updated_by', 'name', 'base_unit_id', 'base_value', 'is_active'];

    protected function casts(): array
    {
        return ['base_value' => 'integer', 'is_active' => 'boolean'];
    }

    public function baseUnit(): BelongsTo
    {
        return $this->belongsTo(Unit::class, 'base_unit_id');
    }

    public function children(): HasMany
    {
        return $this->hasMany(Unit::class, 'base_unit_id');
    }
}
