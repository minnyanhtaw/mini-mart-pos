import { BrowserRouter, HashRouter, Navigate, Route, Routes } from 'react-router-dom'
import { Toaster } from '@/components/ui/sonner'
import { AppErrorBoundary } from '@/components/common/AppErrorBoundary'
import { clearSession, hasStoredSession } from '@/lib/auth'
import { isDesktopShell } from '@/lib/tauri'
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

function WithBoundary({ section, children }: { section: string; children: React.ReactNode }) {
  return <AppErrorBoundary section={section}>{children}</AppErrorBoundary>
}

function RequireAuth({ children }: { children: React.ReactNode }) {
  if (!hasStoredSession()) {
    if (localStorage.getItem('token') !== null || localStorage.getItem('user') !== null) clearSession()
    return <Navigate to="/login" replace />
  }
  return <>{children}</>
}

export default function App() {
  const Router = isDesktopShell() ? HashRouter : BrowserRouter
  return (
    <Router>
      <Routes>
        <Route path="/login" element={<WithBoundary section="Login"><LoginPage /></WithBoundary>} />
        <Route path="/" element={<RequireAuth><WithBoundary section="Dashboard"><DashboardLayout /></WithBoundary></RequireAuth>}>
          <Route index element={<WithBoundary section="Dashboard"><DashboardPage /></WithBoundary>} />
          <Route path="products" element={<WithBoundary section="Products"><ProductsListPage /></WithBoundary>} />
          <Route path="products/create" element={<WithBoundary section="Products"><ProductCreatePage /></WithBoundary>} />
          <Route path="products/:id/edit" element={<WithBoundary section="Products"><ProductEditPage /></WithBoundary>} />
          <Route path="categories" element={<WithBoundary section="Categories"><CategoriesListPage /></WithBoundary>} />
          <Route path="categories/create" element={<WithBoundary section="Categories"><CategoryCreatePage /></WithBoundary>} />
          <Route path="categories/:id/edit" element={<WithBoundary section="Categories"><CategoryEditPage /></WithBoundary>} />
          <Route path="pos" element={<WithBoundary section="POS"><PosPage /></WithBoundary>} />
          <Route path="customers" element={<WithBoundary section="Customers"><CustomersListPage /></WithBoundary>} />
          <Route path="customers/create" element={<WithBoundary section="Customers"><CustomerCreatePage /></WithBoundary>} />
          <Route path="customers/:id/edit" element={<WithBoundary section="Customers"><CustomerEditPage /></WithBoundary>} />
          <Route path="customers/:id/statement" element={<WithBoundary section="Customers"><CustomerStatementPage /></WithBoundary>} />
          <Route path="sales" element={<WithBoundary section="Sales"><SalesListPage /></WithBoundary>} />
          <Route path="sales/:id" element={<WithBoundary section="Sales"><SaleDetailPage /></WithBoundary>} />
          <Route path="inventory" element={<WithBoundary section="Inventory"><InventoryPage /></WithBoundary>} />
          <Route path="stock-movements" element={<WithBoundary section="Inventory"><StockMovementsPage /></WithBoundary>} />
          <Route path="reports" element={<WithBoundary section="Reports"><ReportsPage /></WithBoundary>} />
          <Route path="users" element={<WithBoundary section="Users"><UsersListPage /></WithBoundary>} />
          <Route path="users/create" element={<WithBoundary section="Users"><UserCreatePage /></WithBoundary>} />
          <Route path="users/:id/edit" element={<WithBoundary section="Users"><UserEditPage /></WithBoundary>} />
          <Route path="settings" element={<WithBoundary section="Settings"><SettingsPage /></WithBoundary>} />
        </Route>
        <Route path="*" element={<Navigate to="/" replace />} />
      </Routes>
      <Toaster />
    </Router>
  )
}
