<?php

namespace App\Http\Controllers\Api;

use App\Http\Controllers\Controller;
use App\Models\Customer;
use App\Models\CustomerCreditLedger;
use App\Models\Payment;
use App\Models\Product;
use App\Models\Sale;
use App\Models\SaleItem;
use Carbon\Carbon;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;

class ReportsController extends Controller
{
    public function summary(Request $request): JsonResponse
    {
        $request->validate(['from' => ['nullable', 'date'], 'to' => ['nullable', 'date']]);
        $from = $request->filled('from') ? Carbon::parse($request->string('from'))->startOfDay() : now()->subDays(29)->startOfDay();
        $to = $request->filled('to') ? Carbon::parse($request->string('to'))->endOfDay() : now()->endOfDay();

        $salesQuery = Sale::query()->where('status', 'completed')->whereBetween('created_at', [$from, $to]);
        $salesTotal = (int) (clone $salesQuery)->sum('grand_total');
        $totalDiscount = (int) (clone $salesQuery)->sum('discount_amount');
        $totalTax = (int) (clone $salesQuery)->sum('tax_amount');
        $saleCount = (clone $salesQuery)->count();

        $cogs = (int) SaleItem::query()
            ->join('sales', 'sales.id', '=', 'sale_items.sale_id')
            ->where('sales.status', 'completed')
            ->whereBetween('sales.created_at', [$from, $to])
            ->selectRaw('COALESCE(SUM(sale_items.cost_price * sale_items.quantity), 0) as cogs')
            ->value('cogs');

        $grossProfit = $salesTotal - $cogs;

        $paymentBreakdown = Payment::query()
            ->where('type', 'sale')
            ->whereBetween('created_at', [$from, $to])
            ->select('method')
            ->selectRaw('SUM(amount) as total')
            ->groupBy('method')
            ->pluck('total', 'method');

        $topProducts = SaleItem::query()
            ->join('sales', 'sales.id', '=', 'sale_items.sale_id')
            ->where('sales.status', 'completed')
            ->whereBetween('sales.created_at', [$from, $to])
            ->select('sale_items.product_id')
            ->selectRaw('SUM(sale_items.quantity) as qty')
            ->selectRaw('SUM(sale_items.line_total) as total')
            ->groupBy('sale_items.product_id')
            ->orderByDesc('qty')
            ->limit(10)
            ->with('product:id,name,sku')
            ->get();

        $dailySales = Sale::query()
            ->where('status', 'completed')
            ->whereBetween('created_at', [$from, $to])
            ->selectRaw('DATE(created_at) as date, SUM(grand_total) as total, COUNT(*) as count')
            ->groupByRaw('DATE(created_at)')
            ->orderBy('date')
            ->get();

        $lowStock = Product::query()
            ->where('is_active', true)
            ->whereColumn('stock', '<=', 'min_stock')
            ->with('unit:id,name')
            ->orderBy('stock')
            ->limit(10)
            ->get();

        $creditExtended = (int) CustomerCreditLedger::query()
            ->where('type', 'sale')
            ->whereBetween('created_at', [$from, $to])
            ->sum('amount');
        $collectionsTotal = (int) Payment::query()
            ->where('type', 'repayment')
            ->whereBetween('created_at', [$from, $to])
            ->sum('amount');
        $receivablesTotal = (int) Customer::query()->sum('outstanding_balance');
        $topDebtors = Customer::query()
            ->where('outstanding_balance', '>', 0)
            ->orderByDesc('outstanding_balance')
            ->limit(5)
            ->get(['id', 'name', 'phone', 'outstanding_balance', 'credit_limit']);

        return response()->json([
            'from' => $from->toDateString(),
            'to' => $to->toDateString(),
            'sales_total' => $salesTotal,
            'total_discount' => $totalDiscount,
            'total_tax' => $totalTax,
            'cogs' => $cogs,
            'gross_profit' => $grossProfit,
            'sale_count' => $saleCount,
            'average_sale' => $saleCount > 0 ? (int) round($salesTotal / $saleCount) : 0,
            'payment_breakdown' => $paymentBreakdown,
            'credit_extended' => $creditExtended,
            'collections_total' => $collectionsTotal,
            'receivables_total' => $receivablesTotal,
            'top_debtors' => $topDebtors,
            'top_products' => $topProducts,
            'daily_sales' => $dailySales,
            'low_stock' => $lowStock,
        ]);
    }
}
