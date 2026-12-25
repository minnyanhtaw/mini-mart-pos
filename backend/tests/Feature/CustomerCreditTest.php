<?php

namespace Tests\Feature;

use App\Models\Customer;
use App\Models\Payment;
use App\Models\Product;
use App\Models\Sale;
use App\Models\Unit;
use App\Models\User;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

class CustomerCreditTest extends TestCase
{
    use RefreshDatabase;

    public function test_credit_sale_requires_customer_respects_limit_and_records_ledger(): void
    {
        $user = User::factory()->create();
        $product = $this->createProduct($user);
        $customer = Customer::create(['name' => 'မောင်မောင်', 'credit_limit' => 1000]);

        $this->actingAs($user)->postJson('/api/v1/sales', [
            'payment_method' => 'credit',
            'items' => [['product_id' => $product->id, 'quantity' => 2]],
        ])->assertStatus(422)->assertJsonValidationErrors('customer_id');

        $tight = Customer::create(['name' => 'အေးအေး', 'credit_limit' => 500]);
        $this->actingAs($user)->postJson('/api/v1/sales', [
            'customer_id' => $tight->id,
            'payment_method' => 'credit',
            'items' => [['product_id' => $product->id, 'quantity' => 2]],
        ])->assertStatus(422)->assertJsonValidationErrors('customer_id');

        $sale = $this->actingAs($user)->postJson('/api/v1/sales', [
            'customer_id' => $customer->id,
            'payment_method' => 'credit',
            'items' => [['product_id' => $product->id, 'quantity' => 2]],
        ])->assertCreated()->assertJsonPath('due_amount', 600)->assertJsonPath('payment_status', 'due');

        $this->assertDatabaseHas('customers', ['id' => $customer->id, 'outstanding_balance' => 600]);
        $this->assertDatabaseHas('customer_credit_ledgers', [
            'customer_id' => $customer->id,
            'type' => 'sale',
            'amount' => 600,
            'balance_after' => 600,
            'reference_type' => Sale::class,
            'reference_id' => $sale->json('id'),
        ]);
    }

    public function test_repayment_allocates_due_sales_fifo_and_records_ledger(): void
    {
        $user = User::factory()->create();
        $product = $this->createProduct($user);
        $customer = Customer::create(['name' => 'မောင်မောင်', 'credit_limit' => 2000]);

        $first = $this->actingAs($user)->postJson('/api/v1/sales', [
            'customer_id' => $customer->id,
            'payment_method' => 'credit',
            'items' => [['product_id' => $product->id, 'quantity' => 1]],
        ])->assertCreated()->assertJsonPath('due_amount', 300);

        $second = $this->actingAs($user)->postJson('/api/v1/sales', [
            'customer_id' => $customer->id,
            'payment_method' => 'credit',
            'items' => [['product_id' => $product->id, 'quantity' => 1]],
        ])->assertCreated()->assertJsonPath('due_amount', 300);

        $this->assertDatabaseHas('customers', ['id' => $customer->id, 'outstanding_balance' => 600]);

        $this->actingAs($user)->postJson('/api/v1/customers/'.$customer->id.'/payments', [
            'amount' => 400,
            'method' => 'cash',
        ])->assertCreated()->assertJsonPath('customer.outstanding_balance', 200);

        $this->assertDatabaseHas('sales', ['id' => $first->json('id'), 'due_amount' => 0, 'paid_amount' => 300, 'payment_status' => 'paid']);
        $this->assertDatabaseHas('sales', ['id' => $second->json('id'), 'due_amount' => 200, 'paid_amount' => 100, 'payment_status' => 'due']);
        $this->assertSame(400, (int) Payment::query()->where('type', 'repayment')->sum('amount'));
        $this->assertDatabaseHas('customer_credit_ledgers', [
            'customer_id' => $customer->id,
            'type' => 'repayment',
            'amount' => -400,
            'balance_after' => 200,
        ]);

        $this->actingAs($user)->postJson('/api/v1/customers/'.$customer->id.'/payments', [
            'amount' => 300,
            'method' => 'cash',
        ])->assertStatus(422)->assertJsonValidationErrors('amount');
    }

    public function test_statement_returns_summary_ledger_and_due_sales(): void
    {
        $user = User::factory()->create();
        $product = $this->createProduct($user);
        $customer = Customer::create(['name' => 'မောင်မောင်', 'credit_limit' => 1000]);

        $sale = $this->actingAs($user)->postJson('/api/v1/sales', [
            'customer_id' => $customer->id,
            'payment_method' => 'credit',
            'items' => [['product_id' => $product->id, 'quantity' => 1]],
        ])->assertCreated();

        $this->actingAs($user)->getJson('/api/v1/customers/'.$customer->id.'/statement')
            ->assertOk()
            ->assertJsonPath('summary.outstanding_balance', 300)
            ->assertJsonPath('summary.credit_limit', 1000)
            ->assertJsonPath('summary.due_sales_total', 300)
            ->assertJsonPath('summary.total_repaid', 0)
            ->assertJsonPath('due_sales.0.id', $sale->json('id'))
            ->assertJsonPath('ledgers.0.type', 'sale');
    }

    public function test_voiding_partially_repaid_sale_records_void_and_keeps_repayments(): void
    {
        $user = User::factory()->create();
        $product = $this->createProduct($user);
        $customer = Customer::create(['name' => 'မောင်မောင်', 'credit_limit' => 1000]);

        $sale = $this->actingAs($user)->postJson('/api/v1/sales', [
            'customer_id' => $customer->id,
            'payment_method' => 'credit',
            'items' => [['product_id' => $product->id, 'quantity' => 1]],
        ])->assertCreated();

        $this->actingAs($user)->postJson('/api/v1/customers/'.$customer->id.'/payments', [
            'amount' => 100,
            'method' => 'cash',
        ])->assertCreated();
        $this->assertDatabaseHas('customers', ['id' => $customer->id, 'outstanding_balance' => 200]);

        $this->actingAs($user)->deleteJson('/api/v1/sales/'.$sale->json('id'))->assertOk();

        $this->assertDatabaseHas('customers', ['id' => $customer->id, 'outstanding_balance' => 0]);
        $this->assertDatabaseHas('customer_credit_ledgers', [
            'customer_id' => $customer->id,
            'type' => 'void',
            'amount' => -200,
            'balance_after' => 0,
        ]);
        $this->assertSame(100, (int) Payment::query()->where('type', 'repayment')->sum('amount'));
    }

    public function test_customer_can_be_created_with_opening_credit(): void
    {
        $user = User::factory()->create();

        $customer = $this->actingAs($user)->postJson('/api/v1/customers', [
            'name' => 'မောင်မောင်',
            'opening_balance' => 750,
            'loyalty_points' => 999,
        ])->assertCreated()->assertJsonPath('name', 'မောင်မောင်')->assertJsonPath('outstanding_balance', 750);

        $this->assertSame(0, (int) $customer->json('loyalty_points'));
        $this->assertDatabaseHas('customer_credit_ledgers', [
            'customer_id' => $customer->json('id'),
            'type' => 'opening',
            'amount' => 750,
            'balance_after' => 750,
        ]);
    }

    public function test_outstanding_balance_cannot_be_edited_directly(): void
    {
        $user = User::factory()->create();
        $customer = Customer::create(['name' => 'မောင်မောင်', 'outstanding_balance' => 250]);

        $this->actingAs($user)->putJson('/api/v1/customers/'.$customer->id, [
            'name' => 'မောင်မောင်နိုင်',
            'outstanding_balance' => 9999,
        ])->assertOk()->assertJsonPath('outstanding_balance', 250);

        $this->assertDatabaseHas('customers', ['id' => $customer->id, 'outstanding_balance' => 250]);
    }

    private function createProduct(User $user): Product
    {
        $unit = Unit::create(['name' => 'ပုလင်း', 'base_value' => 1, 'created_by' => $user->id, 'updated_by' => $user->id]);

        return Product::create([
            'unit_id' => $unit->id,
            'name' => 'သောက်ရေ',
            'purchase_price' => 100,
            'selling_price' => 300,
            'stock' => 20,
            'is_active' => true,
            'created_by' => $user->id,
            'updated_by' => $user->id,
        ]);
    }
}
