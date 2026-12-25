<?php

namespace App\Http\Controllers\Api;

use App\Http\Controllers\Controller;
use App\Models\Setting;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;

class SettingsController extends Controller
{
    private const KEYS = ['shop_name', 'currency', 'phone', 'address', 'allow_negative_stock', 'tax_rate', 'receipt_footer'];

    public function index(Request $request): JsonResponse
    {
        if (! $request->user()->hasPermission('settings.manage')) {
            abort(403);
        }

        return response()->json(['data' => $this->settings()]);
    }

    public function receipt(): JsonResponse
    {
        $settings = $this->settings();

        return response()->json(['data' => [
            'shop_name' => $settings['shop_name'],
            'phone' => $settings['phone'],
            'address' => $settings['address'],
            'currency' => $settings['currency'],
            'receipt_footer' => $settings['receipt_footer'],
        ]]);
    }

    public function update(Request $request): JsonResponse
    {
        if (! $request->user()->hasPermission('settings.manage')) {
            abort(403);
        }

        $data = $request->validate([
            'settings' => ['required', 'array'],
        ]);

        foreach ($data['settings'] as $key => $value) {
            if (! in_array($key, self::KEYS, true)) {
                return response()->json(['message' => 'ခွင့်မပြုသော ဆက်တင်: '.$key], 422);
            }
            if ($value !== null && ! is_scalar($value)) {
                return response()->json(['message' => 'တန်ဖိုး မမှန်ပါ: '.$key], 422);
            }
            Setting::set($key, $value === null ? '' : (string) $value);
        }

        return response()->json(['data' => $this->settings()]);
    }

    private function settings(): array
    {
        $stored = Setting::query()->pluck('value', 'key')->toArray();
        $result = [];
        foreach (self::KEYS as $key) {
            $result[$key] = $stored[$key] ?? null;
        }

        return $result;
    }
}
