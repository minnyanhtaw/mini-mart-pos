<?php

return [

    'default' => env('FILESYSTEM_DISK', 'local'),

    'disks' => [

        'local' => [
            'driver' => 'local',
            'root' => storage_path('app/private'),
            'serve' => true,
            'throw' => false,
            'report' => false,
        ],

        'public' => [
            'driver' => 'local',
            'root' => storage_path('app/public'),
            'url' => rtrim(env('APP_URL', 'http://localhost'), '/').'/storage',
            'visibility' => 'public',
            'throw' => false,
            'report' => false,
        ],

        's3' => [
            'driver' => 's3',
            'key' => env('AWS_ACCESS_KEY_ID'),
            'secret' => env('AWS_SECRET_ACCESS_KEY'),
            'region' => env('AWS_DEFAULT_REGION'),
            'bucket' => env('AWS_BUCKET'),
            'url' => env('AWS_URL'),
            'endpoint' => env('AWS_ENDPOINT'),
            'use_path_style_endpoint' => env('AWS_USE_PATH_STYLE_ENDPOINT', false),
            'throw' => false,
            'report' => false,
        ],

        'silo' => [
            'driver' => 's3',
            'key' => env('SILO_KEY', env('AWS_ACCESS_KEY_ID')),
            'secret' => env('SILO_SECRET', env('AWS_SECRET_ACCESS_KEY')),
            'region' => env('SILO_REGION', env('AWS_DEFAULT_REGION', 'us-east-1')),
            'bucket' => env('SILO_BUCKET', env('AWS_BUCKET')),
            'url' => env('SILO_URL'),
            'endpoint' => env('SILO_ENDPOINT', env('AWS_ENDPOINT')),
            'use_path_style_endpoint' => env('SILO_USE_PATH_STYLE_ENDPOINT', true),
            'visibility' => 'private',
            'throw' => true,
            'report' => false,
        ],

        'silo_public' => [
            'driver' => 's3',
            'key' => env('SILO_KEY', env('AWS_ACCESS_KEY_ID')),
            'secret' => env('SILO_SECRET', env('AWS_SECRET_ACCESS_KEY')),
            'region' => env('SILO_REGION', env('AWS_DEFAULT_REGION', 'us-east-1')),
            'bucket' => env('SILO_BUCKET', env('AWS_BUCKET')),
            'url' => env('SILO_URL'),
            'endpoint' => env('SILO_PUBLIC_ENDPOINT', env('SILO_URL', env('SILO_ENDPOINT', env('AWS_ENDPOINT')))),
            'use_path_style_endpoint' => env('SILO_USE_PATH_STYLE_ENDPOINT', true),
            'visibility' => 'private',
            'throw' => true,
            'report' => false,
        ],

    ],

    'links' => [
        public_path('storage') => storage_path('app/public'),
    ],

];
