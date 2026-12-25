<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        Schema::create('sales', function (Blueprint $table) {
            $table->id();
            $table->foreignId('created_by')->nullable()->constrained('users')->nullOnDelete();
            $table->foreignId('updated_by')->nullable()->constrained('users')->nullOnDelete();
            $table->string('invoice_no')->unique();
            $table->foreignId('customer_id')->nullable()->constrained()->nullOnDelete();
            $table->foreignId('user_id')->constrained()->cascadeOnDelete();
            $table->string('status')->default('completed');
            $table->unsignedInteger('subtotal')->default(0);
            $table->unsignedInteger('discount_amount')->default(0);
            $table->string('discount_type')->nullable();
            $table->unsignedInteger('discount_value')->default(0);
            $table->unsignedInteger('tax_amount')->default(0);
            $table->unsignedInteger('grand_total')->default(0);
            $table->unsignedInteger('paid_amount')->default(0);
            $table->unsignedInteger('due_amount')->default(0);
            $table->unsignedInteger('change_amount')->default(0);
            $table->string('payment_status')->default('paid');
            $table->text('note')->nullable();
            $table->timestamp('held_at')->nullable();
            $table->timestamps();
            $table->index(['status', 'created_at']);
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('sales');
    }
};
