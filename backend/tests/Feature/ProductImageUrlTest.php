<?php

namespace Tests\Feature;

use App\Models\Product;
use Illuminate\Support\Facades\Storage;
use Tests\TestCase;

class ProductImageUrlTest extends TestCase
{
    public function test_silo_image_url_is_presigned_on_public_endpoint(): void
    {
        config()->set('filesystems.default', 'silo');
        config()->set('filesystems.disks.silo_public.endpoint', 'http://localhost:9100');
        config()->set('filesystems.disks.silo_public.key', 'test-key');
        config()->set('filesystems.disks.silo_public.secret', 'test-secret');
        config()->set('filesystems.disks.silo_public.bucket', 'lk-mobile');

        $product = new Product(['image_path' => 'products/test.jpg']);

        $this->assertStringStartsWith('http://localhost:9100/lk-mobile/products/test.jpg?', (string) $product->image_url);
        $this->assertStringContainsString('X-Amz-Signature=', (string) $product->image_url);
    }

    public function test_silo_image_url_returns_null_when_presigning_is_unavailable(): void
    {
        config()->set('filesystems.default', 'silo');
        config()->set('filesystems.disks.silo_public.key', null);
        config()->set('filesystems.disks.silo_public.secret', null);

        Storage::shouldReceive('disk')->with('silo_public')->andThrow(new \RuntimeException('Missing credentials'));

        $product = new Product(['image_path' => 'products/test.jpg']);

        $this->assertNull($product->image_url);
    }
}
