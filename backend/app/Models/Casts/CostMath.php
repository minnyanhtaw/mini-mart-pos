<?php

namespace App\Models\Casts;

use Brick\Math\BigDecimal;
use Brick\Math\RoundingMode;

final class CostMath
{
    public const COST_SCALE = 10;

    public const MONEY_SCALE = 2;

    public static function of(int|float|string $value): BigDecimal
    {
        if (is_float($value)) {
            return BigDecimal::of(number_format($value, self::COST_SCALE, '.', ''));
        }

        $plain = trim($value);

        return BigDecimal::of($plain === '' ? '0' : $plain);
    }

    public static function canonical(BigDecimal $decimal): string
    {
        $plain = $decimal->toString();

        if (str_contains($plain, '.')) {
            $plain = rtrim(rtrim($plain, '0'), '.');
        }

        return $plain === '' || $plain === '-0' ? '0' : $plain;
    }

    public static function toScale(int|float|string|BigDecimal $value, int $scale = self::COST_SCALE): string
    {
        $decimal = $value instanceof BigDecimal ? $value : self::of($value);

        return self::canonical($decimal->toScale($scale, RoundingMode::HalfUp));
    }

    public static function quantCost(int|float|string|BigDecimal $value): string
    {
        return self::toScale($value, self::COST_SCALE);
    }

    public static function money(int|float|string|BigDecimal $value): string
    {
        return self::toScale($value, self::MONEY_SCALE);
    }

    public static function divide(int|float|string|BigDecimal $numerator, int $denominator, int $scale = self::COST_SCALE): string
    {
        $decimal = $numerator instanceof BigDecimal ? $numerator : self::of($numerator);

        return self::toScale($decimal->dividedBy((string) $denominator, $scale, RoundingMode::HalfUp), $scale);
    }

    public static function multiply(int|float|string|BigDecimal $left, int|float|string|BigDecimal $right, int $scale = self::COST_SCALE): string
    {
        $a = $left instanceof BigDecimal ? $left : self::of($left);
        $b = $right instanceof BigDecimal ? $right : self::of($right);

        return self::toScale($a->multipliedBy($b), $scale);
    }

    public static function totalCost(int $signedQuantity, string $purchaseUnitCost): string
    {
        return self::money(self::of($purchaseUnitCost)->multipliedBy($signedQuantity));
    }

    public static function entryQuantity(int $signedBaseQuantity, int $conversion): int
    {
        return self::of($signedBaseQuantity)->dividedBy((string) max(1, $conversion), 0, RoundingMode::HalfUp)->toInt();
    }
}
