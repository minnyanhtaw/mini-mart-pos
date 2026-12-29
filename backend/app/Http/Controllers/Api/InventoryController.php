<?php

namespace App\Http\Controllers\Api;

use App\Http\Controllers\Controller;
use App\Models\Casts\CostMath;
use App\Models\Product;
use App\Models\StockMovement;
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
        $q = StockMovement::query()->with([
            'product:id,name,sku,stock,unit_id,purchase_price',
            'product.unit:id,name',
            'product.productUnits:id,product_id,unit_id,conversion_factor',
            'unit:id,name',
            'user:id,name',
        ]);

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

        $paginator = $q->paginate($request->integer('per_page', 10))->withQueryString();
        $paginator->through(fn (StockMovement $movement) => $this->withEntryCostFields($movement));

        return response()->json($paginator);
    }

    public function adjust(Request $request): JsonResponse
    {
        $data = $request->validate([
            'product_id' => ['required', 'exists:products,id'],
            'type' => ['required', 'string', 'in:in,out,opening'],
            'quantity' => ['required', 'integer', 'min:1'],
            'unit_id' => ['nullable', 'integer', 'exists:units,id'],
            'unit_cost' => ['nullable', 'numeric', 'min:0', 'decimal:0,10'],
            'note' => ['nullable', 'string', 'max:1000'],
        ]);

        $movement = DB::transaction(function () use ($data, $request) {
            $product = Product::query()->with('productUnits')->whereKey($data['product_id'])->lockForUpdate()->firstOrFail();
            $unitId = (int) ($data['unit_id'] ?? $product->unit_id);
            $baseUnitId = (int) $product->unit_id;
            $factors = $product->unitConversionFactors();
            $conversion = 1;
            if ($unitId !== $baseUnitId) {
                $productUnit = $product->productUnits->firstWhere('unit_id', $unitId);
                if (! $productUnit) {
                    throw ValidationException::withMessages(['unit_id' => ['ယူနစ် မမှန်ပါ: '.$product->name]]);
                }
                $conversion = max(1, (int) ($factors[$unitId] ?? 1));
            }
            $baseQuantity = (int) $data['quantity'] * $conversion;
            $hasUnitCost = isset($data['unit_cost']);
            $baseCost = $hasUnitCost
                ? CostMath::divide($data['unit_cost'], $conversion)
                : CostMath::quantCost($product->purchase_price ?? '0');
            $purchaseUnitCost = $hasUnitCost
                ? CostMath::quantCost($data['unit_cost'])
                : CostMath::multiply($baseCost, $conversion);
            $purchaseQuantity = $data['type'] === 'out' ? -(int) $data['quantity'] : (int) $data['quantity'];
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

            if ($delta > 0 && $hasUnitCost) {
                $product->update(['purchase_price' => $baseCost]);
                foreach ($product->productUnits as $productUnit) {
                    $unitFactor = max(1, (int) ($factors[(int) $productUnit->unit_id] ?? 1));
                    $productUnit->update([
                        'purchase_price' => (int) $productUnit->unit_id === $unitId
                            ? CostMath::quantCost($data['unit_cost'])
                            : CostMath::multiply($baseCost, $unitFactor),
                    ]);
                }
            }

            return StockMovement::create([
                'product_id' => $product->id,
                'unit_id' => $unitId,
                'user_id' => $request->user()->id,
                'type' => $data['type'],
                'quantity' => $delta,
                'unit_cost' => $baseCost,
                'conversion_factor' => $conversion,
                'purchase_quantity' => $purchaseQuantity,
                'purchase_unit_cost' => $purchaseUnitCost,
                'total_cost' => CostMath::totalCost($purchaseQuantity, $purchaseUnitCost),
                'reference_type' => Product::class,
                'reference_id' => $product->id,
                'note' => $data['note'] ?? null,
            ]);
        });

        $movement->load([
            'product:id,name,sku,stock,unit_id,purchase_price',
            'product.unit:id,name',
            'product.productUnits:id,product_id,unit_id,conversion_factor',
            'unit:id,name',
            'user:id,name',
        ]);

        return response()->json($this->withEntryCostFields($movement), 201);
    }

    private function withEntryCostFields(StockMovement $movement): StockMovement
    {
        $isSale = $movement->type === 'sale';
        $unitId = $movement->unit_id !== null ? (int) $movement->unit_id : null;
        $baseUnitId = (int) ($movement->product?->unit_id ?? 0);
        $storedConversion = $movement->getRawOriginal('conversion_factor');
        $conversion = $storedConversion !== null ? max(1, (int) $storedConversion) : 1;

        if ($storedConversion === null && ! $isSale && $unitId !== null && $unitId !== $baseUnitId && $movement->product) {
            $conversion = max(1, (int) ($movement->product->unitConversionFactors()[$unitId] ?? 1));
        }

        $movement->setAttribute('entry_conversion', $isSale ? 1 : $conversion);

        $quantity = (int) $movement->quantity;
        $purchaseQuantity = $movement->getRawOriginal('purchase_quantity') !== null
            ? (int) $movement->purchase_quantity
            : ($isSale ? $quantity : CostMath::entryQuantity($quantity, $conversion));
        $unitCost = $movement->unit_cost !== null ? CostMath::quantCost($movement->unit_cost) : null;
        $purchaseUnitCost = $movement->getRawOriginal('purchase_unit_cost') !== null
            ? $movement->purchase_unit_cost
            : ($unitCost === null ? null : ($isSale ? $unitCost : CostMath::multiply($unitCost, $conversion)));

        if ($movement->getRawOriginal('purchase_quantity') === null) {
            $movement->setAttribute('purchase_quantity', $purchaseQuantity);
        }
        if ($movement->getRawOriginal('purchase_unit_cost') === null) {
            $movement->setAttribute('purchase_unit_cost', $purchaseUnitCost);
        }
        if ($movement->getRawOriginal('total_cost') === null) {
            $movement->setAttribute('total_cost', $purchaseUnitCost === null ? null : CostMath::totalCost($purchaseQuantity, $purchaseUnitCost));
        }

        return $movement;
    }
}
