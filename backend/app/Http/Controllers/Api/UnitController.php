<?php

namespace App\Http\Controllers\Api;

use App\Http\Controllers\Controller;
use App\Models\Product;
use App\Models\ProductBarcode;
use App\Models\ProductUnit;
use App\Models\Unit;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Illuminate\Validation\ValidationException;

class UnitController extends Controller
{
    public function index(Request $request)
    {
        $q = Unit::query()->with('baseUnit')->withCount('children');

        if ($request->filled('search')) {
            $s = $request->string('search');
            $q->where('name', 'like', "%{$s}%");
        }
        if ($request->filled('is_active')) {
            $q->where('is_active', $request->boolean('is_active'));
        }
        if ($request->filled('base_only') && $request->boolean('base_only')) {
            $q->whereNull('base_unit_id');
        }

        $sort = in_array($request->string('sort')->toString(), ['name', 'base_value', 'created_at'], true)
            ? $request->string('sort')->toString() : 'name';
        $dir = $request->string('dir')->toString() === 'desc' ? 'desc' : 'asc';
        $q->orderBy($sort, $dir);

        if ($request->boolean('all')) {
            return response()->json(['data' => $q->get()]);
        }

        return response()->json($q->paginate($request->integer('per_page', 10))->withQueryString());
    }

    public function destroy(Unit $unit): JsonResponse
    {
        $assigned = Product::query()->where('unit_id', $unit->id)->exists()
            || ProductUnit::query()->where('unit_id', $unit->id)->exists()
            || ProductBarcode::query()->where('unit_id', $unit->id)->exists();

        if ($assigned) {
            throw ValidationException::withMessages(['unit' => ['ယူနစ်ကို အသုံးပြုထားသဖြင့် ဖျက်၍မရပါ']]);
        }

        $unit->delete();

        return response()->json(['message' => 'Deleted']);
    }
}
