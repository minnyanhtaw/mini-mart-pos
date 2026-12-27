<?php

namespace App\Http\Controllers\Api;

use App\Http\Controllers\Controller;
use App\Models\Product;
use App\Models\StockMovement;
use App\Models\Unit;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\DB;
use Illuminate\Validation\ValidationException;

class InventoryController extends Controller
{
    public function index(Request $request): JsonResponse
    {
        $q = Product::query()->with(['category:id,name', 'unit:id,name,base_value', 'productUnits.unit:id,name', 'barcodes']);

        if ($request->filled('search')) {
            $s = $request->string('search');
            $q->where(function ($w) use ($s) {
                $w->where('name', 'like', "%{$s}%")->orWhere('sku', 'like', "%{$s}%")->orWhere('barcode', 'like', "%{$s}%");
            });
        }
        if ($request->string('stock_status')->toString() === 'low') {
            $q->whereColumn('stock', '<=', 'min_stock')->where('stock', '>', 0);
        } elseif ($request->string('stock_status')->toString() === 'out') {
            $q->where('stock', 0);
        } elseif ($request->string('stock_status')->toString() === 'in') {
            $q->whereColumn('stock', '>', 'min_stock');
        }
        if ($request->filled('category_id')) {
            $q->where('category_id', $request->integer('category_id'));
        }

        $sort = in_array($request->string('sort')->toString(), ['name', 'stock', 'selling_price', 'created_at'], true)
            ? $request->string('sort')->toString() : 'created_at';
        $dir = $request->string('dir')->toString() === 'asc' ? 'asc' : 'desc';
        $q->orderBy($sort, $dir)->orderBy('id', $dir);

        return response()->json($q->paginate($request->integer('per_page', 10))->withQueryString());
    }

    public function movements(Request $request): JsonResponse
    {
        $q = StockMovement::query()->with(['product:id,name,sku,stock', 'unit:id,name', 'user:id,name']);

        if ($request->filled('product_id')) {
            $q->where('product_id', $request->integer('product_id'));
        }
        if ($request->filled('type')) {
            $q->where('type', $request->string('type'));
        }
        if ($request->filled('date_from')) {
            $q->whereDate('created_at', '>=', $request->string('date_from'));
        }
        if ($request->filled('date_to')) {
            $q->whereDate('created_at', '<=', $request->string('date_to'));
        }

        $q->orderByDesc('created_at')->orderByDesc('id');

        return response()->json($q->paginate($request->integer('per_page', 10))->withQueryString());
    }

    public function adjust(Request $request): JsonResponse
    {
        $data = $request->validate([
            'product_id' => ['required', 'exists:products,id'],
            'type' => ['required', 'string', 'in:in,out,opening'],
            'quantity' => ['required', 'integer', 'min:1'],
            'unit_id' => ['nullable', 'integer', 'exists:units,id'],
            'unit_cost' => ['nullable', 'integer', 'min:0'],
            'note' => ['nullable', 'string', 'max:1000'],
        ]);

        $movement = DB::transaction(function () use ($data, $request) {
            $product = Product::query()->with('productUnits')->whereKey($data['product_id'])->lockForUpdate()->firstOrFail();
            $conversion = 1;
            $unitId = $data['unit_id'] ?? $product->unit_id;
            $factors = $product->unitConversionFactors();
            if ($unitId !== $product->unit_id) {
                $productUnit = $product->productUnits->firstWhere('unit_id', $unitId);
                if (! $productUnit) {
                    throw ValidationException::withMessages(['unit_id' => ['ယူနစ် မမှန်ပါ: '.$product->name]]);
                }
                $conversion = $factors[$unitId] ?? 1;
            }
            $baseQuantity = $data['quantity'] * $conversion;
            $baseFactor = max(1, (int) (Unit::query()->find((int) $product->unit_id)?->base_value ?: 1));
            $defaultCost = (int) (StockMovement::query()->where('product_id', $product->id)->latest()->value('unit_cost') ?? ($product->purchase_price * $baseFactor));
            $delta = $data['type'] === 'out' ? -$baseQuantity : $baseQuantity;

            if ($delta < 0) {
                $updated = Product::query()
                    ->whereKey($product->id)
                    ->where('stock', '>=', $baseQuantity)
                    ->decrement('stock', $baseQuantity);
                if ($updated === 0) {
                    throw ValidationException::withMessages(['quantity' => ['လက်ကျန်မလုံလောက်ပါ: '.$product->name]]);
                }
                $product->stock = (int) $product->stock - $baseQuantity;
            } else {
                $product->increment('stock', $baseQuantity);
            }

            return StockMovement::create([
                'product_id' => $product->id,
                'unit_id' => $unitId,
                'user_id' => $request->user()->id,
                'type' => $data['type'],
                'quantity' => $delta,
                'unit_cost' => isset($data['unit_cost']) ? (int) round($data['unit_cost'] / $conversion) : $defaultCost,
                'reference_type' => Product::class,
                'reference_id' => $product->id,
                'note' => $data['note'] ?? null,
            ]);
        });

        return response()->json($movement->load(['product:id,name,sku,stock', 'unit:id,name', 'user:id,name']), 201);
    }
}
