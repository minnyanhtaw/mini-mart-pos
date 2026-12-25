<?php

namespace App\Models;

use App\Models\Concerns\HasAuditUsers;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Database\Eloquent\Relations\HasMany;

class Customer extends Model
{
    use HasAuditUsers;

    protected $fillable = ['created_by', 'updated_by', 'name', 'phone', 'email', 'address', 'loyalty_points', 'discount_percent', 'credit_limit', 'outstanding_balance'];

    protected function casts(): array
    {
        return ['loyalty_points' => 'integer', 'discount_percent' => 'integer', 'credit_limit' => 'integer', 'outstanding_balance' => 'integer'];
    }

    public function sales(): HasMany
    {
        return $this->hasMany(Sale::class);
    }

    public function payments(): HasMany
    {
        return $this->hasMany(Payment::class);
    }

    public function creditLedgers(): HasMany
    {
        return $this->hasMany(CustomerCreditLedger::class);
    }
}
