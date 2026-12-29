<?php

use App\Http\Controllers\Api\AuthController;
use App\Http\Controllers\Api\BrandController;
use App\Http\Controllers\Api\CategoryController;
use App\Http\Controllers\Api\CustomerController;
use App\Http\Controllers\Api\DashboardController;
use App\Http\Controllers\Api\InventoryController;
use App\Http\Controllers\Api\ProductController;
use App\Http\Controllers\Api\ReportsController;
use App\Http\Controllers\Api\SaleController;
use App\Http\Controllers\Api\SettingsController;
use App\Http\Controllers\Api\UnitController;
use App\Http\Controllers\Api\UserController;
use Illuminate\Support\Facades\Route;

Route::prefix('v1')->group(function () {
    Route::post('/login', [AuthController::class, 'login']);

    Route::middleware('auth:sanctum')->group(function () {
        Route::post('/logout', [AuthController::class, 'logout']);
        Route::get('/me', [AuthController::class, 'me']);
        Route::get('/dashboard', [DashboardController::class, 'index']);

        Route::apiResource('categories', CategoryController::class);
        Route::apiResource('brands', BrandController::class);
        Route::get('units', [UnitController::class, 'index']);
        Route::delete('units/{unit}', [UnitController::class, 'destroy']);
        Route::apiResource('products', ProductController::class);
        Route::get('/products-barcode/{barcode}', [ProductController::class, 'byBarcode']);
        Route::patch('/products/{product}/selling-price', [ProductController::class, 'updatePrice']);
        Route::patch('/products/{product}/prices', [ProductController::class, 'updatePrices']);
        Route::get('/customers/{customer}/statement', [CustomerController::class, 'statement']);
        Route::post('/customers/{customer}/payments', [CustomerController::class, 'repayment']);
        Route::apiResource('customers', CustomerController::class);
        Route::apiResource('sales', SaleController::class)->except(['update']);
        Route::get('/inventory', [InventoryController::class, 'index']);
        Route::get('/stock-movements', [InventoryController::class, 'movements']);
        Route::post('/inventory/adjustments', [InventoryController::class, 'adjust']);
        Route::get('/reports/summary', [ReportsController::class, 'summary']);
        Route::get('/users/permissions', [UserController::class, 'permissions']);
        Route::apiResource('users', UserController::class);
        Route::get('/settings/receipt', [SettingsController::class, 'receipt']);
        Route::get('/settings', [SettingsController::class, 'index']);
        Route::put('/settings', [SettingsController::class, 'update']);
        Route::post('/settings/logo', [SettingsController::class, 'uploadLogo']);
        Route::delete('/settings/logo', [SettingsController::class, 'deleteLogo']);
    });
});
