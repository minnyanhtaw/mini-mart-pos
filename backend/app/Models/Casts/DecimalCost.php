<?php

namespace App\Models\Casts;

use Illuminate\Contracts\Database\Eloquent\CastsAttributes;
use Illuminate\Database\Eloquent\Model;

class DecimalCost implements CastsAttributes
{
    private int $scale;

    public function __construct(int $scale = CostMath::COST_SCALE)
    {
        $this->scale = $scale;
    }

    public function get(Model $model, string $key, mixed $value, array $attributes): ?string
    {
        if ($value === null) {
            return null;
        }

        return CostMath::toScale(CostMath::of($value), $this->scale);
    }

    public function set(Model $model, string $key, mixed $value, array $attributes): ?string
    {
        if ($value === null || $value === '') {
            return null;
        }

        return CostMath::toScale(CostMath::of($value), $this->scale);
    }
}
