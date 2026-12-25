<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        Schema::create('customer_credit_ledgers', function (Blueprint $table) {
            $table->id();
            $table->foreignId('customer_id')->constrained()->cascadeOnDelete();
            $table->foreignId('user_id')->nullable()->constrained('users')->nullOnDelete();
            $table->foreignId('created_by')->nullable()->constrained('users')->nullOnDelete();
            $table->foreignId('updated_by')->nullable()->constrained('users')->nullOnDelete();
            $table->string('type');
            $table->integer('amount');
            $table->unsignedInteger('balance_after')->default(0);
            $table->string('reference_type')->nullable();
            $table->unsignedBigInteger('reference_id')->nullable();
            $table->string('note')->nullable();
            $table->timestamps();
            $table->index(['customer_id', 'created_at']);
        });

        $now = now();
        DB::table('customers')->where('outstanding_balance', '>', 0)->orderBy('id')->get()
            ->each(function ($customer) use ($now) {
                DB::table('customer_credit_ledgers')->insert([
                    'customer_id' => $customer->id,
                    'type' => 'opening',
                    'amount' => (int) $customer->outstanding_balance,
                    'balance_after' => (int) $customer->outstanding_balance,
                    'note' => 'လက်ရှိ ကြွေးလက်ကျန်',
                    'created_at' => $now,
                    'updated_at' => $now,
                ]);
            });

        Schema::table('payments', function (Blueprint $table) {
            $table->dropConstrainedForeignId('sale_id');
        });
        Schema::table('payments', function (Blueprint $table) {
            $table->foreignId('sale_id')->nullable()->constrained()->nullOnDelete();
        });
    }

    public function down(): void
    {
        Schema::table('payments', function (Blueprint $table) {
            $table->dropConstrainedForeignId('sale_id');
        });
        Schema::table('payments', function (Blueprint $table) {
            $table->foreignId('sale_id')->nullable()->constrained()->cascadeOnDelete();
        });

        Schema::dropIfExists('customer_credit_ledgers');
    }
};
