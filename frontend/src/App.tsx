import { BrowserRouter, HashRouter, Navigate, Route, Routes } from 'react-router-dom'
import { Toaster } from '@/components/ui/sonner'
import { DashboardLayout } from '@/features/dashboard/components/DashboardLayout'
import { LoginPage } from '@/features/auth/pages/LoginPage'
import { DashboardPage } from '@/features/dashboard/pages/DashboardPage'
import { ProductsListPage } from '@/features/products/pages/ProductsListPage'
import { ProductCreatePage } from '@/features/products/pages/ProductCreatePage'
import { ProductEditPage } from '@/features/products/pages/ProductEditPage'
import { CategoriesListPage } from '@/features/categories/pages/CategoriesListPage'
import { CategoryCreatePage } from '@/features/categories/pages/CategoryCreatePage'
import { CategoryEditPage } from '@/features/categories/pages/CategoryEditPage'
import { PosPage } from '@/features/pos/pages/PosPage'
import { CustomersListPage } from '@/features/customers/pages/CustomersListPage'
import { CustomerCreatePage } from '@/features/customers/pages/CustomerCreatePage'
import { CustomerEditPage } from '@/features/customers/pages/CustomerEditPage'
import { CustomerStatementPage } from '@/features/customers/pages/CustomerStatementPage'
import { SalesListPage } from '@/features/sales/pages/SalesListPage'
import { SaleDetailPage } from '@/features/sales/pages/SaleDetailPage'
import { InventoryPage } from '@/features/inventory/pages/InventoryPage'
import { StockMovementsPage } from '@/features/inventory/pages/StockMovementsPage'
import { ReportsPage } from '@/features/reports/pages/ReportsPage'
import { UsersListPage } from '@/features/users/pages/UsersListPage'
import { UserCreatePage } from '@/features/users/pages/UserCreatePage'
import { UserEditPage } from '@/features/users/pages/UserEditPage'
import { SettingsPage } from '@/features/settings/pages/SettingsPage'

function RequireAuth({ children }: { children: React.ReactNode }) {
  const token = localStorage.getItem('token')
  if (!token) return <Navigate to="/login" replace />
  return <>{children}</>
}

export default function App() {
  const isDesktopShell = window.location.protocol === 'file:' || window.location.protocol === 'tauri:'
  const Router = isDesktopShell ? HashRouter : BrowserRouter
  return (
    <Router>
      <Routes>
        <Route path="/login" element={<LoginPage />} />
        <Route path="/" element={<RequireAuth><DashboardLayout /></RequireAuth>}>
          <Route index element={<DashboardPage />} />
          <Route path="products" element={<ProductsListPage />} />
          <Route path="products/create" element={<ProductCreatePage />} />
          <Route path="products/:id/edit" element={<ProductEditPage />} />
          <Route path="categories" element={<CategoriesListPage />} />
          <Route path="categories/create" element={<CategoryCreatePage />} />
          <Route path="categories/:id/edit" element={<CategoryEditPage />} />
          <Route path="pos" element={<PosPage />} />
          <Route path="customers" element={<CustomersListPage />} />
          <Route path="customers/create" element={<CustomerCreatePage />} />
          <Route path="customers/:id/edit" element={<CustomerEditPage />} />
          <Route path="customers/:id/statement" element={<CustomerStatementPage />} />
          <Route path="sales" element={<SalesListPage />} />
          <Route path="sales/:id" element={<SaleDetailPage />} />
          <Route path="inventory" element={<InventoryPage />} />
          <Route path="stock-movements" element={<StockMovementsPage />} />
          <Route path="reports" element={<ReportsPage />} />
          <Route path="users" element={<UsersListPage />} />
          <Route path="users/create" element={<UserCreatePage />} />
          <Route path="users/:id/edit" element={<UserEditPage />} />
          <Route path="settings" element={<SettingsPage />} />
        </Route>
        <Route path="*" element={<Navigate to="/" replace />} />
      </Routes>
      <Toaster />
    </Router>
  )
}
