<?php

namespace App\Http\Controllers\Api;

use App\Http\Controllers\Controller;
use App\Models\Casts\CostMath;
use App\Models\Customer;
use App\Models\Product;
use App\Models\Sale;
use App\Models\SaleItem;
use Brick\Math\BigDecimal;
use Illuminate\Http\Request;
use Illuminate\Support\Carbon;
use Illuminate\Support\Facades\DB;

class DashboardController extends Controller
{
    public function index(Request $request)
    {
        $today = Carbon::today();
        $salesToday = Sale::query()->whereDate('created_at', $today)->where('status', 'completed');
        $todaySales = (float) $salesToday->sum('grand_total');
        $todayProfitDecimal = BigDecimal::zero();
        SaleItem::query()
            ->whereHas('sale', fn ($q) => $q->whereDate('created_at', $today)->where('status', 'completed'))
            ->select('sale_items.cost_price', 'sale_items.unit_price', 'sale_items.quantity', 'sale_items.discount_amount')
            ->orderBy('sale_items.id')
            ->chunk(1000, function ($items) use (&$todayProfitDecimal) {
                foreach ($items as $item) {
                    $margin = BigDecimal::of((int) $item->unit_price)->minus(CostMath::of($item->cost_price ?? '0'));
                    $lineProfit = $margin->multipliedBy((int) $item->quantity)->minus((int) $item->discount_amount);
                    $todayProfitDecimal = $todayProfitDecimal->plus($lineProfit);
                }
            });
        $todayProfit = CostMath::money($todayProfitDecimal);

        $recentSales = Sale::query()->with('customer:id,name')->latest()->limit(8)
            ->get(['id', 'invoice_no', 'customer_id', 'grand_total', 'payment_status', 'status', 'created_at']);

        $bestSelling = SaleItem::query()
            ->select('product_id', DB::raw('SUM(quantity) as qty'), DB::raw('SUM(line_total) as total'))
            ->whereHas('sale', fn ($q) => $q->where('status', 'completed'))
            ->groupBy('product_id')
            ->orderByDesc('qty')
            ->with('product:id,name')
            ->limit(5)
            ->get();

        $days = collect(range(29, 0))->map(function ($i) {
            $date = Carbon::today()->subDays($i);
            $total = (float) Sale::query()->whereDate('created_at', $date)->where('status', 'completed')->sum('grand_total');

            return ['date' => $date->format('Y-m-d'), 'label' => $date->format('M d'), 'total' => $total];
        });

        return response()->json([
            'stats' => [
                'today_sales' => $todaySales,
                'today_profit' => $todayProfit,
                'total_revenue' => (float) Sale::query()->where('status', 'completed')->sum('grand_total'),
                'total_products' => Product::query()->count(),
                'low_stock_products' => Product::query()->where('is_active', true)->whereColumn('stock', '<=', 'min_stock')->where('stock', '>', 0)->count(),
                'out_of_stock_products' => Product::query()->where('is_active', true)->where('stock', '<=', 0)->count(),
                'total_customers' => Customer::query()->count(),
                'total_receivables' => (float) Customer::query()->sum('outstanding_balance'),
                'due_customers_count' => Customer::query()->where('outstanding_balance', '>', 0)->count(),
            ],
            'recent_sales' => $recentSales,
            'best_selling' => $bestSelling,
            'sales_chart' => $days,
        ]);
    }
}
