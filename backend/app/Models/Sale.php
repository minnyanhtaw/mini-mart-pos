<?php

namespace App\Models;

use App\Models\Concerns\HasAuditUsers;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Database\Eloquent\Relations\BelongsTo;
use Illuminate\Database\Eloquent\Relations\HasMany;

class Sale extends Model
{
    use HasAuditUsers;

    protected $fillable = [
        'created_by', 'updated_by', 'invoice_no', 'customer_id', 'user_id', 'status',
        'subtotal', 'discount_amount', 'discount_type', 'discount_value', 'tax_amount',
        'grand_total', 'paid_amount', 'due_amount', 'change_amount', 'payment_status', 'note', 'held_at',
    ];

    protected function casts(): array
    {
        return [
            'subtotal' => 'integer', 'discount_amount' => 'integer', 'discount_value' => 'integer',
            'tax_amount' => 'integer', 'grand_total' => 'integer', 'paid_amount' => 'integer',
            'due_amount' => 'integer', 'change_amount' => 'integer', 'held_at' => 'datetime',
        ];
    }

    public function customer(): BelongsTo
    {
        return $this->belongsTo(Customer::class);
    }

    public function user(): BelongsTo
    {
        return $this->belongsTo(User::class);
    }

    public function items(): HasMany
    {
        return $this->hasMany(SaleItem::class);
    }

    public function payments(): HasMany
    {
        return $this->hasMany(Payment::class);
    }
}
