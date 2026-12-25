<?php

namespace App\Http\Controllers\Api;

use App\Http\Controllers\Controller;
use App\Models\Brand;
use Illuminate\Http\Request;
use Illuminate\Support\Str;

class BrandController extends Controller
{
    public function index(Request $request)
    {
        $q = Brand::query()->withCount('products')->orderBy('name');
        if ($request->boolean('all')) {
            return response()->json(['data' => $q->get()]);
        }

        return response()->json($q->paginate(15));
    }

    public function store(Request $request)
    {
        $data = $request->validate(['name' => ['required', 'string', 'max:255'], 'is_active' => ['boolean']]);
        $data['slug'] = Str::slug($data['name']).'-'.Str::lower(Str::random(4));

        return response()->json(Brand::create($data), 201);
    }

    public function show(Brand $brand)
    {
        return response()->json($brand->loadCount('products'));
    }

    public function update(Request $request, Brand $brand)
    {
        $data = $request->validate(['name' => ['required', 'string', 'max:255'], 'is_active' => ['boolean']]);
        $brand->update($data);

        return response()->json($brand);
    }

    public function destroy(Brand $brand)
    {
        $brand->delete();

        return response()->json(['message' => 'Deleted']);
    }
}
