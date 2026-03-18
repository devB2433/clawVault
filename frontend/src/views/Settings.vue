<template>
  <div class="settings">
    <el-card>
      <template #header>
        <span>系统设置</span>
      </template>

      <el-form label-width="150px">
        <el-form-item label="保险库路径">
          <el-input v-model="settings.vaultPath" disabled />
        </el-form-item>

        <el-form-item label="保险库状态">
          <el-tag :type="vaultStatus.unlocked ? 'success' : 'warning'">
            {{ vaultStatus.unlocked ? '已解锁' : '已锁定' }}
          </el-tag>
        </el-form-item>

        <el-form-item label="TOTP 双因子认证">
          <el-switch v-model="settings.totpEnabled" disabled />
          <el-button v-if="!settings.totpEnabled" type="primary" link disabled>
            启用 TOTP
          </el-button>
        </el-form-item>

        <el-form-item label="会话超时">
          <el-input-number v-model="settings.sessionTimeout" :min="60" :max="86400" disabled />
          <span class="unit">秒</span>
        </el-form-item>

        <el-form-item label="自动锁库">
          <el-switch v-model="settings.autoLock" disabled />
        </el-form-item>

        <el-form-item>
          <el-button type="warning" @click="handleLock" :disabled="!vaultStatus.unlocked">
            立即锁定保险库
          </el-button>
        </el-form-item>
      </el-form>
    </el-card>

    <!-- 团队公用保险库（仅 Server 模式且仅管理员可见） -->
    <el-card v-if="isServerMode && isAdmin" class="shared-vault-card">
      <template #header>
        <div class="card-header">
          <span>团队公用保险库</span>
          <el-tag v-if="sharedVault.initialized && sharedVault.unlocked" type="success" size="small">已解锁</el-tag>
          <el-tag v-else-if="sharedVault.initialized" type="warning" size="small">已锁定</el-tag>
          <el-tag v-else type="info" size="small">未初始化</el-tag>
        </div>
      </template>

      <el-alert type="info" :closable="false" style="margin-bottom: 16px">
        <template #default>
          <p>团队库中的凭证对所有登录用户可见、可用。需先初始化并解锁后，才能在「凭证管理」中创建「团队公用」类型的 Provider。</p>
        </template>
      </el-alert>

      <template v-if="!sharedVault.initialized">
        <p class="shared-desc">首次使用：为团队库设置一个主密码（至少 8 位），与个人 Vault 密码独立。</p>
        <el-form :model="sharedInitForm" :rules="sharedInitRules" ref="sharedInitFormRef" label-width="0" style="max-width: 400px">
          <el-form-item prop="passphrase">
            <el-input v-model="sharedInitForm.passphrase" type="password" placeholder="设置团队库主密码（至少8位）" show-password />
          </el-form-item>
          <el-form-item prop="confirmPassphrase">
            <el-input v-model="sharedInitForm.confirmPassphrase" type="password" placeholder="确认主密码" show-password />
          </el-form-item>
          <el-form-item>
            <el-button type="primary" :loading="sharedLoading" @click="handleSharedInit">初始化团队库</el-button>
          </el-form-item>
        </el-form>
      </template>

      <template v-else-if="!sharedVault.unlocked">
        <p class="shared-desc">团队库已初始化，输入主密码解锁后可添加/使用团队公用凭证。</p>
        <el-form :model="sharedUnlockForm" ref="sharedUnlockFormRef" label-width="0" style="max-width: 400px">
          <el-form-item>
            <el-input v-model="sharedUnlockForm.passphrase" type="password" placeholder="团队库主密码" show-password />
          </el-form-item>
          <el-form-item>
            <el-button type="primary" :loading="sharedLoading" @click="handleSharedUnlock">解锁团队库</el-button>
          </el-form-item>
        </el-form>
      </template>

      <template v-else>
        <p class="shared-desc">团队库已解锁，可在「凭证管理」中创建「团队公用」凭证。</p>
        <el-button type="warning" :loading="sharedLoading" @click="handleSharedLock">锁定团队库</el-button>
      </template>
    </el-card>

    <!-- OpenClaw 集成 -->
    <el-card class="openclaw-card">
      <template #header>
        <div class="card-header">
          <span>OpenClaw 集成配置</span>
          <el-button type="primary" size="small" :loading="loadingProviders" @click="loadProviders">
            刷新 Provider 列表
          </el-button>
        </div>
      </template>

      <el-alert
        title="使用说明"
        type="info"
        :closable="false"
        style="margin-bottom: 16px"
      >
        <template #default>
          <p>将以下配置粘贴到 OpenClaw 的 <code>openclaw.json</code> 中，即可让 OpenClaw 通过 Blingsec Vault 安全获取凭证。</p>
          <p>Resolver 二进制文件位于：<code>{{ resolverPath }}</code></p>
        </template>
      </el-alert>

      <!-- Resolver 路径配置 -->
      <el-form label-width="160px" style="margin-bottom: 16px">
        <el-form-item label="Resolver 路径">
          <el-input
            v-model="resolverPath"
            placeholder="例如: C:\path\to\blingsec-resolver.exe"
            style="width: 480px"
          />
          <el-button type="primary" link style="margin-left: 8px" @click="generateConfig">
            重新生成配置
          </el-button>
        </el-form-item>
      </el-form>

      <!-- 生成的配置 -->
      <div class="config-section">
        <div class="config-header">
          <span class="config-label">openclaw.json 配置片段</span>
          <el-button type="primary" size="small" @click="copyConfig">
            一键复制
          </el-button>
        </div>
        <pre class="config-code">{{ generatedConfig }}</pre>
      </div>

      <!-- HTTP 代理说明 -->
      <el-divider content-position="left">HTTP 代理使用方式</el-divider>
      <el-alert type="success" :closable="false" style="margin-bottom: 12px">
        <template #default>
          Daemon 在 <code>http://127.0.0.1:50001/proxy</code> 提供 HTTP 代理端点，支持所有 HTTP 方法。
        </template>
      </el-alert>

      <div class="config-section">
        <div class="config-header">
          <span class="config-label">代理请求示例（curl）</span>
          <el-button type="primary" size="small" @click="copyProxyExample">
            复制示例
          </el-button>
        </div>
        <pre class="config-code">{{ proxyExample }}</pre>
      </div>

      <!-- Provider 列表 -->
      <el-divider content-position="left">已配置的 Providers</el-divider>
      <el-empty v-if="providers.length === 0" description="暂无 Provider，请先在 Providers 页面添加" />
      <el-table v-else :data="providers" size="small">
        <el-table-column prop="name" label="名称" />
        <el-table-column prop="type" label="类型">
          <template #default="{ row }">
            <el-tag size="small" :type="typeTagMap[row.type] || 'info'">{{ row.type }}</el-tag>
          </template>
        </el-table-column>
        <el-table-column label="OpenClaw SecretRef 引用">
          <template #default="{ row }">
            <code class="ref-code">{{ (row.type === 'username_password' || row.type === 'basic') ? `id: "${row.name}" 或 "${row.name}/username"、"${row.name}/password"` : `id: "${row.name}"` }}</code>
          </template>
        </el-table-column>
      </el-table>
    </el-card>

    <el-card class="danger-zone">
      <template #header>
        <span class="danger-title">危险操作</span>
      </template>

      <el-button type="danger" @click="handleReset">
        重置保险库
      </el-button>
      <p class="warning-text">此操作将删除所有已保存的凭证，且不可恢复。</p>
    </el-card>

    <!-- API Token 管理（server 模式） -->
    <el-card v-if="isServerMode" class="token-card">
      <template #header>
        <div class="card-header">
          <span>API Token 管理</span>
          <el-button type="primary" size="small" @click="showCreateTokenDialog = true">
            生成新 Token
          </el-button>
        </div>
      </template>

      <el-alert type="info" :closable="false" style="margin-bottom: 16px">
        <template #default>
          <p>API Token 供 <strong>Resolver</strong> 在远程服务端模式下使用。生成后请立即保存，之后将无法再次查看。</p>
          <p style="margin-top: 8px; font-family: monospace; font-size: 12px;">
            blingsec-resolver --daemon-url https://vault.example.com:50001 --token YOUR_TOKEN
          </p>
        </template>
      </el-alert>

      <el-table :data="apiTokens" size="small" v-loading="loadingTokens">
        <el-table-column prop="name" label="名称" />
        <el-table-column prop="created_at" label="创建时间" width="200" />
        <el-table-column prop="last_used_at" label="最后使用" width="200">
          <template #default="{ row }">
            {{ row.last_used_at || '从未使用' }}
          </template>
        </el-table-column>
        <el-table-column label="操作" width="100">
          <template #default="{ row }">
            <el-button type="danger" size="small" link @click="handleRevokeToken(row.id)">撤销</el-button>
          </template>
        </el-table-column>
      </el-table>

      <el-empty v-if="apiTokens.length === 0 && !loadingTokens" description="暂无 API Token" />
    </el-card>

    <!-- 创建 Token 对话框 -->
    <el-dialog v-model="showCreateTokenDialog" title="生成 API Token" width="480px">
      <el-form :model="newTokenForm" label-width="80px">
        <el-form-item label="名称">
          <el-input v-model="newTokenForm.name" placeholder="如：Resolver on MacBook" />
        </el-form-item>
      </el-form>

      <!-- 显示新生成的 Token -->
      <div v-if="createdToken" class="new-token-alert">
        <el-alert type="success" :closable="false">
          <template #title>Token 已生成！请立即复制，之后将无法再次查看。</template>
        </el-alert>
        <div class="token-value">
          <code>{{ createdToken }}</code>
          <el-button type="primary" link @click="copyToken">复制</el-button>
        </div>
      </div>

      <template #footer>
        <el-button @click="closeTokenDialog">{{ createdToken ? '关闭' : '取消' }}</el-button>
        <el-button v-if="!createdToken" type="primary" :loading="creatingToken" @click="handleCreateToken">生成</el-button>
      </template>
    </el-dialog>

    <!-- 用户管理（仅管理员） -->
    <el-card v-if="isServerMode && isAdmin" class="users-card">
      <template #header>
        <div class="card-header">
          <span>用户管理</span>
          <el-button type="primary" size="small" :loading="loadingUsers" @click="loadUsers">刷新</el-button>
        </div>
      </template>
      <el-table :data="usersList" size="small" v-loading="loadingUsers">
        <el-table-column prop="username" label="用户名" />
        <el-table-column prop="is_admin" label="管理员" width="120">
          <template #default="{ row }">
            <el-tag v-if="row.is_admin" type="warning" size="small">管理员</el-tag>
            <el-tag v-else type="info" size="small">普通用户</el-tag>
          </template>
        </el-table-column>
        <el-table-column label="操作" width="140">
          <template #default="{ row }">
            <el-button
              v-if="row.username !== authStore.username"
              type="primary"
              size="small"
              link
              :loading="settingAdminRow === row.username"
              @click="toggleAdmin(row)"
            >
              {{ row.is_admin ? '取消管理员' : '设为管理员' }}
            </el-button>
            <span v-else class="current-user-hint">当前用户</span>
          </template>
        </el-table-column>
      </el-table>
      <el-empty v-if="usersList.length === 0 && !loadingUsers" description="暂无用户或无权限" />
    </el-card>
  </div>
</template>

<script setup lang="ts">
import { reactive, ref, computed, onMounted } from 'vue'
import { useRouter } from 'vue-router'
import { ElMessage, ElMessageBox } from 'element-plus'
import { api } from '@/utils/api'
import { useAuthStore } from '@/stores/auth'

const router = useRouter()
const authStore = useAuthStore()

const settings = reactive({
  vaultPath: '~/.blingsec/vault.enc',
  totpEnabled: false,
  sessionTimeout: 1800,
  autoLock: true
})

const vaultStatus = reactive({
  initialized: false,
  unlocked: false
})

// 运行模式与当前用户是否管理员
const isServerMode = ref(false)
const isAdmin = ref(false)

// 团队公用保险库（server 模式）
const sharedVault = reactive({ initialized: false, unlocked: false })
const sharedInitForm = reactive({ passphrase: '', confirmPassphrase: '' })
const sharedUnlockForm = reactive({ passphrase: '' })
const sharedInitFormRef = ref()
const sharedUnlockFormRef = ref()
const sharedLoading = ref(false)
const sharedInitRules = {
  passphrase: [
    { required: true, message: '请设置主密码', trigger: 'blur' },
    { min: 8, message: '主密码至少8位', trigger: 'blur' }
  ],
  confirmPassphrase: [
    { required: true, message: '请确认主密码', trigger: 'blur' },
    {
      validator: (_rule: unknown, value: string, callback: (err?: Error) => void) => {
        if (value !== sharedInitForm.passphrase) callback(new Error('两次输入的密码不一致'))
        else callback()
      },
      trigger: 'blur'
    }
  ]
}

// 用户管理（仅管理员）
interface UserInfo { username: string; is_admin: boolean }
const usersList = ref<UserInfo[]>([])
const loadingUsers = ref(false)
const settingAdminRow = ref('')

// API Token 管理（server 模式）
interface APITokenInfo {
  id: string
  name: string
  created_at: string
  last_used_at?: string
}
const apiTokens = ref<APITokenInfo[]>([])
const loadingTokens = ref(false)
const showCreateTokenDialog = ref(false)
const newTokenForm = reactive({ name: '' })
const createdToken = ref('')
const creatingToken = ref(false)

// OpenClaw 集成相关
const resolverPath = ref('C:\\path\\to\\blingsec-resolver.exe')
const providers = ref<Array<{ name: string; type: string; description?: string; base_url?: string }>>([])
const loadingProviders = ref(false)

const typeTagMap: Record<string, string> = {
  api_key: 'primary',
  username_password: 'success',
  basic: 'warning',
  oauth2: 'danger',
  custom: 'info'
}

const generatedConfig = computed(() => {
  const modelsProviders: Record<string, unknown> = {}

  for (const p of providers.value) {
    if (p.type === 'api_key') {
      const entry: Record<string, unknown> = {
        apiKey: { source: 'exec', provider: 'blingsec', id: p.name }
      }
      if (p.base_url) entry.baseUrl = p.base_url
      modelsProviders[p.name] = entry
    } else if (p.type === 'username_password' || p.type === 'basic') {
      const entry: Record<string, unknown> = {
        username: { source: 'exec', provider: 'blingsec', id: p.name + '/username' },
        password: { source: 'exec', provider: 'blingsec', id: p.name + '/password' }
      }
      if (p.base_url) entry.baseUrl = p.base_url
      modelsProviders[p.name] = entry
    } else {
      const entry: Record<string, unknown> = {
        credential: { source: 'exec', provider: 'blingsec', id: p.name }
      }
      if (p.base_url) entry.baseUrl = p.base_url
      modelsProviders[p.name] = entry
    }
  }

  const config = {
    secrets: {
      providers: {
        blingsec: {
          source: 'exec',
          command: resolverPath.value,
          jsonOnly: true,
          timeout: 30000
        }
      }
    },
    models: {
      providers: modelsProviders
    }
  }

  return JSON.stringify(config, null, 2)
})

const proxyExample = computed(() => {
  const providerName = providers.value.length > 0 ? providers.value[0].name : 'my-provider'
  return `curl -X POST http://127.0.0.1:50001/proxy \\
  -H "X-Blingsec-Provider: ${providerName}" \\
  -H "X-Blingsec-Target: https://api.example.com/v1/chat" \\
  -H "Content-Type: application/json" \\
  -d '{"model":"gpt-4","messages":[{"role":"user","content":"Hello"}]}'`
})

async function loadStatus() {
  try {
    const response = await api.get('/vault/status')
    vaultStatus.initialized = response.data.initialized
    vaultStatus.unlocked = response.data.unlocked
    isServerMode.value = response.data.mode === 'server'
    if (response.data.vault_path) {
      settings.vaultPath = response.data.vault_path
    }
    if (isServerMode.value) {
      isAdmin.value = authStore.isAdmin
      await authStore.fetchMe()
      isAdmin.value = authStore.isAdmin
      await loadSharedVaultStatus()
      if (isAdmin.value) await loadUsers()
    }
  } catch (error) {
    console.error('Failed to load vault status:', error)
  }
}

async function loadSharedVaultStatus() {
  if (!isServerMode.value) return
  try {
    const response = await api.get('/vault/shared-status')
    sharedVault.initialized = !!response.data.initialized
    sharedVault.unlocked = !!response.data.unlocked
  } catch (error) {
    console.error('Failed to load shared vault status:', error)
    sharedVault.initialized = false
    sharedVault.unlocked = false
  }
}

async function handleSharedInit() {
  try {
    await sharedInitFormRef.value?.validate()
    sharedLoading.value = true
    await api.post('/vault/shared-init', { passphrase: sharedInitForm.passphrase })
    ElMessage.success('团队库初始化成功')
    sharedInitForm.passphrase = ''
    sharedInitForm.confirmPassphrase = ''
    await loadSharedVaultStatus()
  } catch (error: unknown) {
    const msg = (error as { response?: { data?: { error?: string } } })?.response?.data?.error || '初始化失败'
    ElMessage.error(msg)
  } finally {
    sharedLoading.value = false
  }
}

async function handleSharedUnlock() {
  if (!sharedUnlockForm.passphrase) {
    ElMessage.warning('请输入团队库主密码')
    return
  }
  try {
    sharedLoading.value = true
    await api.post('/vault/shared-unlock', { passphrase: sharedUnlockForm.passphrase })
    ElMessage.success('团队库已解锁')
    sharedUnlockForm.passphrase = ''
    await loadSharedVaultStatus()
  } catch (error: unknown) {
    const msg = (error as { response?: { data?: { error?: string } } })?.response?.data?.error || '解锁失败'
    ElMessage.error(msg)
  } finally {
    sharedLoading.value = false
  }
}

async function handleSharedLock() {
  try {
    sharedLoading.value = true
    await api.post('/vault/shared-lock')
    ElMessage.success('团队库已锁定')
    await loadSharedVaultStatus()
  } catch (error: unknown) {
    const msg = (error as { response?: { data?: { error?: string } } })?.response?.data?.error || '锁定失败'
    ElMessage.error(msg)
  } finally {
    sharedLoading.value = false
  }
}

async function loadProviders() {
  loadingProviders.value = true
  try {
    const response = await api.get('/providers')
    providers.value = response.data.providers || []
  } catch (error) {
    console.error('Failed to load providers:', error)
    ElMessage.error('加载 Provider 列表失败')
  } finally {
    loadingProviders.value = false
  }
}

function generateConfig() {
  // computed 会自动重新计算，这里只需提示
  ElMessage.success('配置已更新')
}

function copyConfig() {
  navigator.clipboard.writeText(generatedConfig.value).then(() => {
    ElMessage.success('配置已复制到剪贴板')
  }).catch(() => {
    ElMessage.error('复制失败，请手动复制')
  })
}

function copyProxyExample() {
  navigator.clipboard.writeText(proxyExample.value).then(() => {
    ElMessage.success('示例已复制到剪贴板')
  }).catch(() => {
    ElMessage.error('复制失败，请手动复制')
  })
}

async function handleLock() {
  try {
    await api.post('/vault/lock')
    vaultStatus.unlocked = false
    ElMessage.success('保险库已锁定')
    authStore.clearAuth()
    router.push({ name: 'Login' })
  } catch (error) {
    ElMessage.error('锁定失败')
  }
}

async function handleReset() {
  try {
    await ElMessageBox.confirm(
      '确定要重置保险库吗？此操作将删除所有已保存的凭证，且不可恢复！',
      '危险操作',
      {
        type: 'warning',
        confirmButtonText: '确认重置',
        cancelButtonText: '取消'
      }
    )

    ElMessage.info('此功能需要手动删除保险库文件后重新初始化')
  } catch {
    // 用户取消
  }
}

// ─── API Token 管理（server 模式）────────────────────────────────────────────

async function loadAPITokens() {
  if (!isServerMode.value) return
  loadingTokens.value = true
  try {
    const response = await api.get('/auth/tokens')
    apiTokens.value = response.data.tokens || []
  } catch (error) {
    console.error('Failed to load tokens:', error)
  } finally {
    loadingTokens.value = false
  }
}

async function handleCreateToken() {
  creatingToken.value = true
  try {
    const response = await api.post('/auth/tokens', { name: newTokenForm.name || 'My Token' })
    createdToken.value = response.data.token
    await loadAPITokens()
  } catch (error: any) {
    ElMessage.error(error.response?.data?.error || '创建 Token 失败')
  } finally {
    creatingToken.value = false
  }
}

async function handleRevokeToken(tokenId: string) {
  try {
    await ElMessageBox.confirm('确定要撤销此 Token 吗？', '撤销 Token', {
      type: 'warning',
      confirmButtonText: '确认撤销',
      cancelButtonText: '取消'
    })
    await api.delete(`/auth/tokens/${tokenId}`)
    ElMessage.success('Token 已撤销')
    await loadAPITokens()
  } catch {
    // 用户取消或失败
  }
}

function copyToken() {
  navigator.clipboard.writeText(createdToken.value).then(() => {
    ElMessage.success('Token 已复制到剪贴板')
  }).catch(() => {
    ElMessage.error('复制失败，请手动复制')
  })
}

function closeTokenDialog() {
  showCreateTokenDialog.value = false
  createdToken.value = ''
  newTokenForm.name = ''
}

async function loadUsers() {
  if (!isAdmin.value) return
  loadingUsers.value = true
  try {
    const response = await api.get('/users')
    usersList.value = response.data.users || []
  } catch (error) {
    console.error('Failed to load users:', error)
    ElMessage.error('加载用户列表失败')
  } finally {
    loadingUsers.value = false
  }
}

async function toggleAdmin(row: UserInfo) {
  settingAdminRow.value = row.username
  try {
    await api.put(`/users/${encodeURIComponent(row.username)}/admin`, { is_admin: !row.is_admin })
    ElMessage.success(row.is_admin ? '已取消管理员' : '已设为管理员')
    await loadUsers()
  } catch (error: unknown) {
    const msg = (error as { response?: { data?: { error?: string } } })?.response?.data?.error || '操作失败'
    ElMessage.error(msg)
  } finally {
    settingAdminRow.value = ''
  }
}

onMounted(() => {
  loadStatus()
  loadProviders()
  loadAPITokens()
})
</script>

<style scoped>
.settings {
  padding: 0;
}

.unit {
  margin-left: 10px;
  color: #909399;
}

.danger-zone {
  margin-top: 20px;
  border: 1px solid #F56C6C;
}

.danger-title {
  color: #F56C6C;
}

.warning-text {
  margin-top: 10px;
  color: #909399;
  font-size: 12px;
}

.openclaw-card {
  margin-top: 20px;
}

.card-header {
  display: flex;
  justify-content: space-between;
  align-items: center;
}

.config-section {
  background: #f5f7fa;
  border-radius: 4px;
  padding: 12px;
  margin-bottom: 16px;
}

.config-header {
  display: flex;
  justify-content: space-between;
  align-items: center;
  margin-bottom: 8px;
}

.config-label {
  font-size: 13px;
  font-weight: 500;
  color: #606266;
}

.config-code {
  background: #1e1e1e;
  color: #d4d4d4;
  border-radius: 4px;
  padding: 12px;
  font-family: 'Courier New', Consolas, monospace;
  font-size: 12px;
  line-height: 1.6;
  overflow-x: auto;
  white-space: pre;
  margin: 0;
}

.ref-code {
  font-family: 'Courier New', Consolas, monospace;
  font-size: 11px;
  color: #409eff;
  background: #ecf5ff;
  padding: 2px 6px;
  border-radius: 3px;
}

code {
  font-family: 'Courier New', Consolas, monospace;
  background: #f0f0f0;
  padding: 1px 4px;
  border-radius: 3px;
  font-size: 13px;
}

.shared-vault-card {
  margin-top: 20px;
}

.shared-desc {
  margin: 0 0 12px 0;
  color: #606266;
  font-size: 13px;
  line-height: 1.6;
}

.users-card {
  margin-top: 20px;
}

.current-user-hint {
  font-size: 12px;
  color: #909399;
}

.token-card {
  margin-top: 20px;
}

.new-token-alert {
  margin-top: 16px;
}

.token-value {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 12px;
  background: #f0f9eb;
  border: 1px solid #b3e19d;
  border-radius: 4px;
  margin-top: 12px;
}

.token-value code {
  flex: 1;
  word-break: break-all;
  font-size: 12px;
  color: #67c23a;
  background: transparent;
  padding: 0;
}
</style>
