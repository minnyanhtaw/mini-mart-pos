<?php

namespace App\Http\Controllers\Api;

use App\Http\Controllers\Controller;
use App\Models\Permission;
use App\Models\User;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\DB;
use Illuminate\Validation\Rule;

class UserController extends Controller
{
    public function index(Request $request): JsonResponse
    {
        if (! $request->user()->hasPermission('users.manage')) {
            abort(403);
        }

        $q = User::query()->with('permissions:id,name,slug,group');

        if ($request->filled('search')) {
            $s = $request->string('search');
            $q->where(function ($w) use ($s) {
                $w->where('name', 'like', "%{$s}%")->orWhere('email', 'like', "%{$s}%")->orWhere('phone', 'like', "%{$s}%");
            });
        }
        if ($request->filled('permission')) {
            $q->whereHas('permissions', fn ($p) => $p->where('slug', $request->string('permission')));
        }

        $q->orderBy('name');

        if ($request->boolean('all')) {
            return response()->json(['data' => $q->get()]);
        }

        return response()->json($q->paginate($request->integer('per_page', 10))->withQueryString());
    }

    public function store(Request $request): JsonResponse
    {
        if (! $request->user()->hasPermission('users.manage')) {
            abort(403);
        }

        $data = $this->validateData($request);
        $permissions = $data['permission_ids'] ?? [];
        unset($data['permission_ids']);

        $user = DB::transaction(function () use ($data, $permissions) {
            $user = User::create($data);
            $user->permissions()->sync($permissions);

            return $user;
        });

        return response()->json($user->load('permissions:id,name,slug,group'), 201);
    }

    public function show(Request $request, User $user): JsonResponse
    {
        if (! $request->user()->hasPermission('users.manage')) {
            abort(403);
        }

        return response()->json($user->load('permissions:id,name,slug,group'));
    }

    public function update(Request $request, User $user): JsonResponse
    {
        if (! $request->user()->hasPermission('users.manage')) {
            abort(403);
        }

        $data = $this->validateData($request, $user->id);
        $permissions = array_key_exists('permission_ids', $data) ? $data['permission_ids'] : null;
        unset($data['permission_ids']);

        DB::transaction(function () use ($user, $data, $permissions) {
            $user->update($data);
            if ($permissions !== null) {
                $user->permissions()->sync($permissions);
            }
        });

        return response()->json($user->load('permissions:id,name,slug,group'));
    }

    public function destroy(Request $request, User $user): JsonResponse
    {
        if (! $request->user()->hasPermission('users.manage')) {
            abort(403);
        }
        if ($user->id === $request->user()->id) {
            return response()->json(['message' => 'မိမိအကောင့်ကို ဖျက်၍မရပါ'], 422);
        }

        $user->delete();

        return response()->json(['message' => 'Deleted']);
    }

    public function permissions(Request $request): JsonResponse
    {
        if (! $request->user()->hasPermission('users.manage')) {
            abort(403);
        }

        return response()->json(['data' => Permission::query()->orderBy('group')->orderBy('name')->get()]);
    }

    private function validateData(Request $request, ?int $id = null): array
    {
        return $request->validate([
            'name' => ['required', 'string', 'max:255'],
            'email' => ['required', 'email', 'max:255', Rule::unique('users', 'email')->ignore($id)],
            'phone' => ['nullable', 'string', 'max:50'],
            'password' => [$id ? 'nullable' : 'required', 'string', 'min:8'],
            'is_active' => ['nullable', 'boolean'],
            'permission_ids' => ['nullable', 'array'],
            'permission_ids.*' => ['exists:permissions,id'],
        ]);
    }
}
