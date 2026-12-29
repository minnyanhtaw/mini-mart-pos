<?php

namespace App\Http\Controllers\Api;

use App\Http\Controllers\Controller;
use App\Models\Setting;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\Storage;

class SettingsController extends Controller
{
    private const KEYS = ['shop_name', 'currency', 'phone', 'address', 'allow_negative_stock', 'receipt_footer'];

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
            'shop_logo' => $settings['shop_logo'],
            'shop_logo_url' => $settings['shop_logo_url'],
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

    public function uploadLogo(Request $request): JsonResponse
    {
        if (! $request->user()->hasPermission('settings.manage')) {
            abort(403);
        }

        $request->validate([
            'logo' => ['required', 'image', 'mimes:png,jpg,jpeg,webp', 'max:2048'],
        ]);

        $disk = (string) config('filesystems.default');
        $path = $request->file('logo')->store('settings', $disk);

        $this->deleteStoredLogo(Setting::get('shop_logo'), $disk);
        Setting::set('shop_logo', $path);

        return response()->json(['data' => $this->settings()]);
    }

    public function deleteLogo(Request $request): JsonResponse
    {
        if (! $request->user()->hasPermission('settings.manage')) {
            abort(403);
        }

        $this->deleteStoredLogo(Setting::get('shop_logo'), (string) config('filesystems.default'));
        Setting::set('shop_logo', '');

        return response()->json(['data' => $this->settings()]);
    }

    private function deleteStoredLogo(mixed $path, string $disk): void
    {
        if (! is_string($path) || ! str_starts_with($path, 'settings/')) {
            return;
        }

        try {
            Storage::disk($disk)->delete($path);
        } catch (\Throwable) {
        }
    }

    private function shopLogoUrl(?string $path): ?string
    {
        if (! $path) {
            return null;
        }
        if (str_starts_with($path, 'http://') || str_starts_with($path, 'https://')) {
            return $path;
        }

        $default = (string) config('filesystems.default');
        $config = config('filesystems.disks.'.$default) ?? [];

        if (($config['driver'] ?? null) === 's3') {
            try {
                return Storage::disk($default === 'silo' ? 'silo_public' : $default)
                    ->temporaryUrl($path, now()->addHours(24));
            } catch (\Throwable) {
                return null;
            }
        }

        if (! empty($config['url'])) {
            return rtrim((string) $config['url'], '/').'/'.ltrim($path, '/');
        }

        return '/storage/'.ltrim($path, '/');
    }

    private function settings(): array
    {
        $stored = Setting::query()->pluck('value', 'key')->toArray();
        $result = [];
        foreach (self::KEYS as $key) {
            $result[$key] = $stored[$key] ?? null;
        }
        $result['shop_logo'] = ($stored['shop_logo'] ?? '') !== '' ? $stored['shop_logo'] : null;
        $result['shop_logo_url'] = $this->shopLogoUrl($result['shop_logo']);

        return $result;
    }
}
