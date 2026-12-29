<?php

namespace App\Http\Controllers\Api;

use App\Http\Controllers\Controller;
use App\Models\Casts\CostMath;
use App\Models\Product;
use App\Models\StockMovement;
use App\Models\Unit;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Storage;
use Illuminate\Support\Str;
use Illuminate\Validation\ValidationException;

class ProductController extends Controller
{
    public function index(Request $request): JsonResponse
    {
        $q = Product::query()->with(['category:id,name', 'brand:id,name', 'unit:id,name,base_value', 'productUnits.unit:id,name', 'barcodes'])
            ->withCount('barcodes');

        if ($request->filled('search')) {
            $s = $request->string('search');
            $q->where(function ($w) use ($s) {
                $w->where('name', 'like', "%{$s}%")
                    ->orWhere('barcode', 'like', "%{$s}%")
                    ->orWhere('sku', 'like', "%{$s}%");
            });
        }
        if ($request->filled('category_id')) {
            $q->where('category_id', $request->integer('category_id'));
        }
        if ($request->filled('status')) {
            $q->where('is_active', $request->string('status')->toString() === 'active');
        }
        if ($request->boolean('low_stock')) {
            $q->whereColumn('stock', '<=', 'min_stock')->where('stock', '>', 0);
        }
        if ($request->boolean('out_of_stock')) {
            $q->where('stock', '<=', 0);
        }
        if ($request->boolean('pos')) {
            $q->where('is_active', true);
        }

        $sort = in_array($request->string('sort')->toString(), ['name', 'selling_price', 'stock', 'created_at'], true)
            ? $request->string('sort')->toString() : 'created_at';
        $dir = $request->string('dir')->toString() === 'asc' ? 'asc' : 'desc';
        $q->orderBy($sort, $dir)->orderBy('id', $dir);

        if ($request->boolean('all')) {
            return response()->json(['data' => $q->get()]);
        }

        return response()->json($q->paginate($request->integer('per_page', 10))->withQueryString());
    }

    public function store(Request $request): JsonResponse
    {
        $data = $this->validateData($request);
        $barcodes = $data['barcodes'] ?? [];
        $productUnits = $data['product_units'] ?? [];
        $restockUnitInput = $data['restock_unit_id'] ?? null;
        $restockCost = $data['restock_cost'] ?? null;
        $restockQty = $data['restock_quantity'] ?? null;
        $baseCostOverridden = (bool) ($data['base_cost_overridden'] ?? false);
        unset($data['barcodes'], $data['product_units'], $data['image_path'], $data['sku'], $data['restock_unit_id'], $data['restock_cost'], $data['restock_quantity'], $data['base_cost_overridden']);
        $image = $request->file('image');

        $product = DB::transaction(function () use ($data, $barcodes, $productUnits, $restockUnitInput, $restockCost, $restockQty, $baseCostOverridden, $image, $request) {
            $userId = $request->user()?->id;
            $this->resolveUnits($data, $productUnits, $userId);
            $restockUnitId = $restockUnitInput !== null ? $this->resolveUnitId($restockUnitInput, $userId) : (int) $data['unit_id'];
            $factors = [(int) $data['unit_id'] => 1];
            $cumulative = 1;
            foreach ($productUnits as $unit) {
                $cumulative *= (int) $unit['conversion_factor'];
                $factors[(int) $unit['unit_id']] = $cumulative;
            }
            $conversion = 1;
            if ($restockUnitId !== (int) $data['unit_id']) {
                $restockUnit = collect($productUnits)->first(fn ($u) => (int) $u['unit_id'] === $restockUnitId);
                if (! $restockUnit) {
                    throw ValidationException::withMessages(['restock_unit_id' => ['ဝယ်သည့်ယူနစ် မမှန်ပါ']]);
                }
                $conversion = $factors[$restockUnitId] ?? 1;
            }
            if ($restockCost !== null && ! $baseCostOverridden) {
                $data['purchase_price'] = CostMath::divide($restockCost, $conversion);
                foreach ($productUnits as &$unit) {
                    if (! isset($unit['purchase_price'])) {
                        $unitId = (int) $unit['unit_id'];
                        $unit['purchase_price'] = $unitId === $restockUnitId
                            ? CostMath::quantCost($restockCost)
                            : CostMath::multiply($data['purchase_price'], max(1, $factors[$unitId] ?? 1));
                    }
                }
                unset($unit);
            } else {
                $data['purchase_price'] = CostMath::quantCost($data['purchase_price']);
            }
            if ($restockQty !== null) {
                $data['stock'] = (int) $restockQty * $conversion;
            }
            $data['sku'] = $this->generateSku();
            if ($image) {
                $data['image_path'] = $image->store('products', config('filesystems.default'));
            }
            $product = Product::create($data);
            $this->syncProductUnits($product, $productUnits, (int) $product->unit_id);
            $this->syncBarcodes($product, $barcodes, $productUnits);
            if ((int) $product->stock > 0) {
                $restockUnitName = Unit::query()->find($restockUnitId)?->name;
                $baseUnitName = Unit::query()->find((int) $product->unit_id)?->name;
                $note = 'Opening stock';
                if ($restockQty !== null && $conversion > 1) {
                    $note = 'Opening stock ('.$restockQty.' '.$restockUnitName.' × '.$conversion.' = '.$product->stock.' '.$baseUnitName.')';
                }
                $openingPurchaseQuantity = $restockQty !== null
                    ? (int) $restockQty
                    : CostMath::entryQuantity((int) $product->stock, $conversion);
                $openingPurchaseUnitCost = $restockCost !== null && ! $baseCostOverridden
                    ? CostMath::quantCost($restockCost)
                    : CostMath::multiply($product->purchase_price ?? '0', $conversion);
                StockMovement::create([
                    'product_id' => $product->id,
                    'unit_id' => $restockUnitId,
                    'user_id' => $userId,
                    'type' => 'opening',
                    'quantity' => $product->stock,
                    'unit_cost' => $product->purchase_price,
                    'conversion_factor' => $conversion,
                    'purchase_quantity' => $openingPurchaseQuantity,
                    'purchase_unit_cost' => $openingPurchaseUnitCost,
                    'total_cost' => CostMath::totalCost($openingPurchaseQuantity, $openingPurchaseUnitCost),
                    'note' => $note,
                ]);
            }

            return $product;
        });

        return response()->json($product->load(['category:id,name', 'brand:id,name', 'unit:id,name,base_value', 'barcodes', 'productUnits.unit:id,name']), 201);
    }

    public function show(Product $product): JsonResponse
    {
        return response()->json($product->load(['category', 'brand', 'unit', 'barcodes', 'productUnits.unit']));
    }

    public function update(Request $request, Product $product): JsonResponse
    {
        $data = $this->validateData($request, $product->id);
        $barcodes = $data['barcodes'] ?? [];
        $productUnits = $data['product_units'] ?? [];
        unset($data['barcodes'], $data['product_units'], $data['image_path'], $data['sku'], $data['stock'], $data['restock_unit_id'], $data['restock_cost'], $data['restock_quantity'], $data['base_cost_overridden']);
        $image = $request->file('image');

        DB::transaction(function () use ($product, $data, $barcodes, $productUnits, $image, $request) {
            $this->resolveUnits($data, $productUnits, $request->user()?->id);
            if ($image) {
                if ($product->image_path) {
                    try {
                        Storage::disk(config('filesystems.default'))->delete($product->image_path);
                    } catch (\Throwable) {
                    }
                }
                $data['image_path'] = $image->store('products', config('filesystems.default'));
            }
            $data['purchase_price'] = CostMath::quantCost($data['purchase_price']);
            $product->update($data);
            $this->syncProductUnits($product, $productUnits, (int) $product->unit_id);
            $this->syncBarcodes($product, $barcodes, $productUnits);
        });

        return response()->json($product->load(['category:id,name', 'brand:id,name', 'unit:id,name,base_value', 'barcodes', 'productUnits.unit:id,name']));
    }

    public function updatePrice(Request $request, Product $product): JsonResponse
    {
        $data = $request->validate([
            'selling_price' => ['required', 'integer', 'min:0'],
        ]);
        $product->update($data);

        return response()->json($product->load(['category:id,name', 'brand:id,name', 'unit:id,name,base_value', 'barcodes', 'productUnits.unit:id,name']));
    }

    public function updatePrices(Request $request, Product $product): JsonResponse
    {
        $data = $request->validate([
            'selling_price' => ['nullable', 'integer', 'min:0'],
            'wholesale_price' => ['nullable', 'integer', 'min:0'],
            'product_units' => ['nullable', 'array'],
            'product_units.*.id' => ['required', 'integer', 'exists:product_units,id'],
            'product_units.*.selling_price' => ['nullable', 'integer', 'min:0'],
            'product_units.*.wholesale_price' => ['nullable', 'integer', 'min:0'],
        ]);

        DB::transaction(function () use ($product, $data) {
            $base = collect($data)->only(['selling_price', 'wholesale_price'])->filter(fn ($v) => $v !== null)->all();
            if ($base !== []) {
                $product->update($base);
            }

            foreach ($data['product_units'] ?? [] as $unit) {
                $values = collect($unit)->only(['selling_price', 'wholesale_price'])
                    ->filter(fn ($v) => $v !== null)->all();
                if ($values !== []) {
                    $product->productUnits()->whereKey($unit['id'])->update($values);
                }
            }
        });

        return response()->json($product->load(['category:id,name', 'brand:id,name', 'unit:id,name,base_value', 'barcodes', 'productUnits.unit:id,name']));
    }

    public function destroy(Product $product): JsonResponse
    {
        $product->delete();

        return response()->json(['message' => 'Deleted']);
    }

    public function byBarcode(string $barcode): JsonResponse
    {
        $product = Product::query()
            ->where('is_active', true)
            ->where(function ($q) use ($barcode) {
                $q->where('barcode', $barcode)
                    ->orWhereHas('barcodes', fn ($b) => $b->where('barcode', $barcode));
            })
            ->with(['category:id,name', 'unit:id,name,base_value', 'productUnits.unit:id,name', 'barcodes'])
            ->first();

        if (! $product) {
            return response()->json(['message' => 'Product not found'], 404);
        }

        $unitId = $product->barcodes->firstWhere('barcode', $barcode)?->unit_id ?? $product->unit_id;
        $matchedUnit = null;
        if ($unitId === $product->unit_id) {
            $matchedUnit = [
                'unit_id' => $product->unit_id,
                'unit_name' => $product->unit?->name ?? '',
                'selling_price' => (int) $product->selling_price,
                'wholesale_price' => (int) ($product->wholesale_price ?? 0),
                'conversion' => 1,
            ];
        } else {
            $productUnit = $product->productUnits->firstWhere('unit_id', $unitId);
            if ($productUnit) {
                $matchedUnit = [
                    'unit_id' => $productUnit->unit_id,
                    'unit_name' => $productUnit->unit?->name ?? '',
                    'selling_price' => (int) ($productUnit->selling_price ?? $product->selling_price),
                    'wholesale_price' => (int) ($productUnit->wholesale_price ?? $product->wholesale_price ?? 0),
                    'conversion' => $product->unitConversionFactors()[$unitId] ?? 1,
                ];
            }
        }

        return response()->json(array_merge($product->toArray(), ['matched_unit' => $matchedUnit]));
    }

    private function validateData(Request $request, ?int $id = null): array
    {
        if (is_string($request->input('product_units'))) {
            $decoded = json_decode((string) $request->input('product_units'), true);
            if (is_array($decoded)) {
                $request->merge(['product_units' => $decoded]);
            }
        }

        $data = $request->validate([
            'category_id' => ['nullable', 'exists:categories,id'],
            'brand_id' => ['nullable', 'exists:brands,id'],
            'unit_id' => ['required'],
            'name' => ['required', 'string', 'max:255'],
            'barcode' => ['nullable', 'string', 'max:100', 'unique:products,barcode'.($id ? ','.$id : '')],
            'image' => ['nullable', 'image', 'max:2048'],
            'purchase_price' => ['required', 'numeric', 'min:0', 'decimal:0,10'],
            'selling_price' => ['required', 'integer', 'min:0'],
            'wholesale_price' => ['nullable', 'integer', 'min:0'],
            'stock' => ['nullable', 'integer', 'min:0'],
            'min_stock' => ['nullable', 'integer', 'min:0'],
            'restock_unit_id' => ['nullable'],
            'restock_cost' => ['nullable', 'numeric', 'min:0', 'decimal:0,10'],
            'restock_quantity' => ['nullable', 'integer', 'min:0'],
            'base_cost_overridden' => ['nullable', 'boolean'],
            'is_active' => ['boolean'],
            'barcodes' => ['nullable', 'array'],
            'barcodes.*' => ['nullable', 'string', 'max:100'],
            'product_units' => ['nullable', 'array'],
            'product_units.*.unit_id' => ['required', 'different:unit_id'],
            'product_units.*.conversion_factor' => ['required', 'integer', 'min:1'],
            'product_units.*.purchase_price' => ['nullable', 'numeric', 'min:0', 'decimal:0,10'],
            'product_units.*.selling_price' => ['nullable', 'integer', 'min:0'],
            'product_units.*.wholesale_price' => ['nullable', 'integer', 'min:0'],
            'product_units.*.barcode' => ['nullable', 'string', 'max:100'],
        ], [], [
            'product_units.*.conversion_factor.required' => 'ပြောင်းလဲနှုန်း လိုအပ်သည်',
            'product_units.*.conversion_factor.integer' => 'ပြောင်းလဲနှုန်း ၁ နှင့်အထက် ဂဏန်းအပြည့်ဖြစ်ရပါမည်',
            'product_units.*.conversion_factor.min' => 'ပြောင်းလဲနှုန်း ၁ နှင့်အထက် ဖြစ်ရပါမည်',
        ]);

        $codes = collect([$data['barcode'] ?? null])
            ->merge($data['barcodes'] ?? [])
            ->merge(collect($data['product_units'] ?? [])->pluck('barcode'))
            ->filter()
            ->map(fn ($c) => trim((string) $c))
            ->unique();

        $conflict = Product::query()
            ->when($id, fn ($q) => $q->where('id', '!=', $id))
            ->where(fn ($q) => $q->whereIn('barcode', $codes)
                ->orWhereHas('barcodes', fn ($b) => $b->whereIn('barcode', $codes)))
            ->exists();

        if ($conflict) {
            throw ValidationException::withMessages(['barcode' => ['ဘားကုဒ် အခြား ပစ္စည်းတွင် အသုံးပြုထားပါသည်']]);
        }

        return $data;
    }

    private function resolveUnits(array &$data, array &$productUnits, ?int $userId): void
    {
        $data['unit_id'] = $this->resolveUnitId($data['unit_id'], $userId);
        foreach ($productUnits as &$unit) {
            $unit['unit_id'] = $this->resolveUnitId($unit['unit_id'], $userId);
        }
        unset($unit);
    }

    private function resolveUnitId(mixed $value, ?int $userId): int
    {
        $value = trim((string) $value);
        if (str_starts_with($value, 'new:')) {
            $name = trim(substr($value, 4));
            if ($name === '') {
                throw ValidationException::withMessages(['unit_id' => ['ယူနစ်အမည် လိုအပ်သည်']]);
            }
            $existing = Unit::query()->where('name', $name)->first();
            if ($existing) {
                return (int) $existing->id;
            }

            return (int) Unit::create([
                'name' => $name,
                'base_value' => 1,
                'is_active' => true,
                'created_by' => $userId,
                'updated_by' => $userId,
            ])->id;
        }

        if (! ctype_digit($value)) {
            throw ValidationException::withMessages(['unit_id' => ['ယူနစ် မမှန်ပါ']]);
        }

        $unit = Unit::query()->find((int) $value);
        if (! $unit) {
            throw ValidationException::withMessages(['unit_id' => ['ယူနစ် မမှန်ပါ']]);
        }

        return (int) $unit->id;
    }

    private function syncProductUnits(Product $product, array $units, int $baseUnitId): void
    {
        $product->productUnits()->delete();
        $seen = [$baseUnitId];

        foreach ($units as $unit) {
            $unitId = (int) $unit['unit_id'];
            if (in_array($unitId, $seen, true)) {
                continue;
            }
            $seen[] = $unitId;
            $product->productUnits()->create([
                'unit_id' => $unitId,
                'conversion_factor' => (int) $unit['conversion_factor'],
                'purchase_price' => isset($unit['purchase_price']) ? CostMath::quantCost($unit['purchase_price']) : null,
                'selling_price' => $unit['selling_price'] ?? null,
                'wholesale_price' => $unit['wholesale_price'] ?? null,
                'is_purchase_unit' => false,
                'is_sale_unit' => true,
            ]);
        }
    }

    private function syncBarcodes(Product $product, array $barcodes, array $productUnits): void
    {
        $product->barcodes()->delete();
        $seen = array_filter([trim((string) $product->barcode)]);

        foreach ($barcodes as $code) {
            $code = trim((string) $code);
            if ($code === '' || in_array($code, $seen, true)) {
                continue;
            }
            $seen[] = $code;
            $product->barcodes()->create(['barcode' => $code, 'unit_id' => null]);
        }

        foreach ($productUnits as $unit) {
            $code = trim((string) ($unit['barcode'] ?? ''));
            if ($code === '' || in_array($code, $seen, true)) {
                continue;
            }
            $seen[] = $code;
            $product->barcodes()->create([
                'barcode' => $code,
                'unit_id' => (int) $unit['unit_id'],
                'label' => 'unit',
            ]);
        }
    }

    private function generateSku(): string
    {
        do {
            $sku = 'MM'.strtoupper(Str::random(8));
        } while (Product::where('sku', $sku)->exists());

        return $sku;
    }
}
