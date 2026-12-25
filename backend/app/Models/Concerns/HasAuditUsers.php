<?php

namespace App\Models\Concerns;

use Illuminate\Support\Facades\Auth;

trait HasAuditUsers
{
    public static function bootHasAuditUsers(): void
    {
        static::creating(function ($model) {
            $userId = Auth::id();
            if ($userId) {
                $model->created_by = $model->created_by ?: $userId;
                $model->updated_by = $model->updated_by ?: $userId;
            }
        });

        static::updating(function ($model) {
            $userId = Auth::id();
            if ($userId) {
                $model->updated_by = $userId;
            }
        });
    }
}
