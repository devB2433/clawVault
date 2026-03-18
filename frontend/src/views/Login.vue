<template>
  <div class="login-container">
    <el-card class="login-card">
      <template #header>
        <div class="card-header">
          <h2>Blingsec Vault</h2>
          <p v-if="isServerMode">多租户凭证管理系统</p>
          <p v-else>本地凭证管理系统</p>
          <el-tag v-if="isServerMode" type="warning" size="small" style="margin-top: 6px">Server 模式</el-tag>
          <el-tag v-else type="success" size="small" style="margin-top: 6px">本地模式</el-tag>
        </div>
      </template>

      <!-- ===== Server 模式：账号密码登录 ===== -->
      <div v-if="isServerMode">
        <!-- server 模式：已登录，需要解锁 vault -->
        <div v-if="serverLoggedIn">
          <el-alert type="success" :closable="false" style="margin-bottom: 16px">
            <template #title>已登录为 <strong>{{ serverUsername }}</strong>，请输入 Vault 主密码</template>
          </el-alert>

          <!-- vault 未初始化 -->
          <div v-if="!vaultInitialized" class="init-section">
            <el-alert type="info" :closable="false" style="margin-bottom: 16px">
              <template #title>首次使用 - 初始化个人保险库</template>
              <p style="margin: 8px 0 0; line-height: 1.6;">为您的账号设置一个 Vault 主密码（与登录密码独立）。</p>
            </el-alert>
            <el-form :model="initForm" :rules="initRules" ref="initFormRef" label-width="0" @keyup.enter="handleInit">
              <el-form-item prop="passphrase">
                <el-input v-model="initForm.passphrase" type="password" placeholder="设置 Vault 主密码（至少8位）" show-password @keyup.enter="handleInit" />
              </el-form-item>
              <el-form-item prop="confirmPassphrase">
                <el-input v-model="initForm.confirmPassphrase" type="password" placeholder="确认 Vault 主密码" show-password @keyup.enter="handleInit" />
              </el-form-item>
              <el-form-item>
                <el-button type="primary" :loading="initializing" @click="handleInit" style="width: 100%">初始化 Vault</el-button>
              </el-form-item>
            </el-form>
          </div>

          <!-- vault 已初始化，解锁 -->
          <div v-else>
            <el-form :model="unlockForm" ref="unlockFormRef" label-width="0" @keyup.enter="handleServerUnlock">
              <el-form-item>
                <el-input v-model="unlockForm.passphrase" type="password" placeholder="输入 Vault 主密码" show-password @keyup.enter="handleServerUnlock" />
              </el-form-item>
              <el-form-item>
                <el-button type="primary" :loading="loading" @click="handleServerUnlock" style="width: 100%">解锁 Vault</el-button>
              </el-form-item>
            </el-form>
          </div>

          <el-divider />
          <el-button link @click="handleServerLogout">切换账号</el-button>
        </div>

        <!-- server 模式：账号密码登录 -->
        <div v-else>
          <!-- 注册/登录切换 -->
          <el-tabs v-model="serverTab" stretch style="margin-bottom: 8px">
            <el-tab-pane label="登录" name="login" />
            <el-tab-pane label="注册" name="register" />
          </el-tabs>

          <!-- 登录表单 -->
          <el-form v-if="serverTab === 'login'" :model="serverForm" :rules="serverRules" ref="serverFormRef" label-width="0" @keyup.enter="handleServerLogin">
            <el-form-item prop="username">
              <el-input v-model="serverForm.username" placeholder="用户名" @keyup.enter="handleServerLogin" />
            </el-form-item>
            <el-form-item prop="password">
              <el-input v-model="serverForm.password" type="password" placeholder="密码" show-password @keyup.enter="handleServerLogin" />
            </el-form-item>
            <el-form-item>
              <el-button type="primary" :loading="loading" @click="handleServerLogin" style="width: 100%">登录</el-button>
            </el-form-item>
          </el-form>

          <!-- 注册表单 -->
          <el-form v-else :model="registerForm" :rules="registerRules" ref="registerFormRef" label-width="0" @keyup.enter="handleRegister">
            <el-form-item prop="username">
              <el-input v-model="registerForm.username" placeholder="用户名" @keyup.enter="handleRegister" />
            </el-form-item>
            <el-form-item prop="password">
              <el-input v-model="registerForm.password" type="password" placeholder="密码（至少6位）" show-password @keyup.enter="handleRegister" />
            </el-form-item>
            <el-form-item prop="confirmPassword">
              <el-input v-model="registerForm.confirmPassword" type="password" placeholder="确认密码" show-password @keyup.enter="handleRegister" />
            </el-form-item>
            <el-form-item>
              <el-button type="primary" :loading="registering" @click="handleRegister" style="width: 100%">注册账号</el-button>
            </el-form-item>
          </el-form>
        </div>
      </div>

      <!-- ===== Local 模式：原有流程 ===== -->
      <div v-else>
        <!-- 未初始化状态 -->
        <div v-if="!vaultInitialized" class="init-section">
          <el-alert type="info" :closable="false" style="margin-bottom: 20px;">
            <template #title><strong>首次使用 - 初始化保险库</strong></template>
            <p style="margin: 8px 0 0; line-height: 1.6;">请设置一个主密码来加密您的凭证。</p>
          </el-alert>

          <div class="path-info">
            <el-icon><Folder /></el-icon>
            <span>保险库位置：<code>~/.blingsec/vault.enc</code></span>
          </div>

          <el-form :model="initForm" :rules="initRules" ref="initFormRef" label-width="0" @keyup.enter="handleInit">
            <el-form-item prop="passphrase">
              <el-input v-model="initForm.passphrase" type="password" placeholder="设置主密码（至少8位）" show-password @keyup.enter="handleInit" />
            </el-form-item>
            <el-form-item prop="confirmPassphrase">
              <el-input v-model="initForm.confirmPassphrase" type="password" placeholder="确认主密码" show-password @keyup.enter="handleInit" />
            </el-form-item>
            <el-form-item>
              <el-button type="primary" :loading="initializing" @click="handleInit" style="width: 100%">初始化保险库</el-button>
            </el-form-item>
          </el-form>
        </div>

        <!-- 已初始化状态 - 登录 -->
        <div v-else>
          <div class="path-info">
            <el-icon><Folder /></el-icon>
            <span>保险库：<code>~/.blingsec/vault.enc</code></span>
          </div>

          <el-form :model="form" :rules="rules" ref="formRef" label-width="0" @keyup.enter="handleLogin">
            <el-form-item prop="passphrase">
              <el-input v-model="form.passphrase" type="password" placeholder="输入主密码解锁保险库" show-password @keyup.enter="handleLogin" />
            </el-form-item>
            <el-form-item>
              <el-button type="primary" :loading="loading" @click="handleLogin" style="width: 100%">解锁保险库</el-button>
            </el-form-item>
          </el-form>
        </div>
      </div>
    </el-card>

    <div class="footer-info">
      <p v-if="isServerMode">连接到 Vault 服务器 · 数据存储在服务端</p>
      <p v-else>所有凭证加密存储在本地，不会上传到任何服务器</p>
    </div>
  </div>
</template>

<script setup lang="ts">
import { ref, reactive, onMounted, nextTick } from 'vue'
import { useRouter } from 'vue-router'
import { ElMessage } from 'element-plus'
import { Folder } from '@element-plus/icons-vue'
import { api } from '@/utils/api'
import { useAuthStore } from '@/stores/auth'

const router = useRouter()
const authStore = useAuthStore()

// refs
const formRef = ref()
const initFormRef = ref()
const unlockFormRef = ref()
const serverFormRef = ref()
const registerFormRef = ref()

// 状态
const loading = ref(false)
const initializing = ref(false)
const vaultInitialized = ref(false)
const isServerMode = ref(false)

// server 模式专属状态
const serverLoggedIn = ref(false)
const serverUsername = ref('')
const serverSessionId = ref('')
const serverIsAdmin = ref(false)
// 暂存 server 模式登录后的 jwt token，用于后续 vault 操作
const serverJwtToken = ref('')

// local 模式表单
const form = reactive({ passphrase: '' })
const initForm = reactive({ passphrase: '', confirmPassphrase: '' })
const unlockForm = reactive({ passphrase: '' })

// server 模式账号密码表单
const serverTab = ref<'login' | 'register'>('login')
const serverForm = reactive({ username: '', password: '' })
const registerForm = reactive({ username: '', password: '', confirmPassword: '' })
const registering = ref(false)

const serverRules = {
  username: [{ required: true, message: '请输入用户名', trigger: 'blur' }],
  password: [{ required: true, message: '请输入密码', trigger: 'blur' }]
}

const registerRules = {
  username: [{ required: true, message: '请输入用户名', trigger: 'blur' }],
  password: [
    { required: true, message: '请输入密码', trigger: 'blur' },
    { min: 6, message: '密码至少6位', trigger: 'blur' }
  ],
  confirmPassword: [
    { required: true, message: '请确认密码', trigger: 'blur' },
    {
      validator: (_rule: any, value: string, callback: any) => {
        if (value !== registerForm.password) callback(new Error('两次输入密码不一致'))
        else callback()
      },
      trigger: 'blur'
    }
  ]
}

const rules = {
  passphrase: [{ required: true, message: '请输入主密码', trigger: 'blur' }]
}

const initRules = {
  passphrase: [
    { required: true, message: '请设置主密码', trigger: 'blur' },
    { min: 8, message: '主密码至少8位', trigger: 'blur' }
  ],
  confirmPassphrase: [
    { required: true, message: '请确认主密码', trigger: 'blur' },
    {
      validator: (_rule: any, value: string, callback: any) => {
        if (value !== initForm.passphrase) callback(new Error('两次输入的密码不一致'))
        else callback()
      },
      trigger: 'blur'
    }
  ]
}

// ─── 初始化检查 ──────────────────────────────────────────────────────────────

async function checkVaultStatus() {
  try {
    const response = await api.get('/vault/status')
    const data = response.data
    isServerMode.value = data.mode === 'server'
    vaultInitialized.value = data.initialized
  } catch {
    vaultInitialized.value = false
  }
}

// ─── Local 模式 ──────────────────────────────────────────────────────────────

async function handleInit() {
  try {
    await initFormRef.value.validate()
    initializing.value = true

    const initResponse = await api.post('/vault/init', { passphrase: initForm.passphrase })
    if (initResponse.data.success) {
      if (isServerMode.value) {
        // server 模式：初始化后直接解锁，再跳转
        const unlockResp = await api.post('/vault/unlock', { passphrase: initForm.passphrase })
        if (unlockResp.data.success) {
          authStore.setAuth(serverJwtToken.value, serverSessionId.value, serverUsername.value, serverIsAdmin.value)
          ElMessage.success('Vault 初始化并解锁成功')
          await nextTick()
          router.replace({ name: 'Dashboard' })
        } else {
          ElMessage.error(unlockResp.data.error || '解锁失败')
        }
      } else {
        // local 模式：初始化后用 passphrase 登录
        const loginResponse = await api.post('/auth/login', { passphrase: initForm.passphrase })
        authStore.setAuth(loginResponse.data.token, loginResponse.data.session_id)
        ElMessage.success('保险库初始化成功')
        await nextTick()
        router.replace({ name: 'Dashboard' })
      }
    } else {
      ElMessage.error(initResponse.data.error || '初始化失败')
    }
  } catch (error: any) {
    const msg = error.response?.data?.error || error.message || '初始化失败'
    ElMessage.error(msg)
  } finally {
    initializing.value = false
  }
}

async function handleLogin() {
  try {
    await formRef.value.validate()
    loading.value = true
    const response = await api.post('/auth/login', { passphrase: form.passphrase })
    authStore.setAuth(response.data.token, response.data.session_id)
    ElMessage.success('解锁成功')
    await nextTick()
    router.replace({ name: 'Dashboard' })
  } catch (error: any) {
    ElMessage.error(error.response?.data?.error || error.message || '登录失败')
  } finally {
    loading.value = false
  }
}

// ─── Server 模式 ─────────────────────────────────────────────────────────────

async function handleServerLogin() {
  try {
    await serverFormRef.value.validate()
    loading.value = true

    // 第一步：账号密码登录，获取 JWT（内含 daemon_token）
    const response = await api.post('/auth/login', {
      username: serverForm.username,
      password: serverForm.password
    })

    serverJwtToken.value = response.data.token
    serverSessionId.value = response.data.session_id || ''
    serverUsername.value = response.data.username || serverForm.username
    serverIsAdmin.value = !!response.data.is_admin

    // 暂存 JWT，后续查询 vault 状态
    api.defaults.headers.common['Authorization'] = `Bearer ${serverJwtToken.value}`

    // 第二步：查询该用户的 vault 状态
    const statusResp = await api.get('/vault/status')
    vaultInitialized.value = statusResp.data.initialized

    serverLoggedIn.value = true
  } catch (error: any) {
    ElMessage.error(error.response?.data?.error || '账号或密码错误')
  } finally {
    loading.value = false
  }
}

async function handleServerUnlock() {
  try {
    loading.value = true

    // server 模式解锁：需要 JWT（含 daemon_token）
    const response = await api.post('/vault/unlock', {
      passphrase: unlockForm.passphrase
    })

    if (response.data.success) {
      authStore.setAuth(serverJwtToken.value, serverSessionId.value, serverUsername.value, serverIsAdmin.value)
      ElMessage.success('Vault 解锁成功')
      await nextTick()
      router.replace({ name: 'Dashboard' })
    } else {
      ElMessage.error(response.data.error || '解锁失败')
    }
  } catch (error: any) {
    ElMessage.error(error.response?.data?.error || '主密码错误')
  } finally {
    loading.value = false
  }
}

async function handleRegister() {
  try {
    await registerFormRef.value.validate()
    registering.value = true
    await api.post('/auth/register', {
      username: registerForm.username,
      password: registerForm.password
    })
    ElMessage.success('注册成功，请登录')
    serverTab.value = 'login'
    serverForm.username = registerForm.username
    serverForm.password = ''
    registerForm.username = ''
    registerForm.password = ''
    registerForm.confirmPassword = ''
  } catch (error: any) {
    ElMessage.error(error.response?.data?.error || '注册失败')
  } finally {
    registering.value = false
  }
}

function handleServerLogout() {
  serverLoggedIn.value = false
  serverUsername.value = ''
  serverSessionId.value = ''
  serverIsAdmin.value = false
  serverJwtToken.value = ''
  delete api.defaults.headers.common['Authorization']
  serverForm.username = ''
  serverForm.password = ''
  unlockForm.passphrase = ''
}

onMounted(() => {
  checkVaultStatus()
})
</script>

<style scoped>
.login-container {
  display: flex;
  flex-direction: column;
  justify-content: center;
  align-items: center;
  min-height: 100vh;
  background: linear-gradient(135deg, #667eea 0%, #764ba2 100%);
}

.login-card {
  width: 420px;
}

.card-header {
  text-align: center;
}

.card-header h2 {
  margin: 0;
  color: #303133;
}

.card-header p {
  margin: 8px 0 0;
  color: #909399;
  font-size: 14px;
}

.init-section {
  margin-bottom: 10px;
}

.path-info {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 12px;
  background: #f5f7fa;
  border-radius: 4px;
  margin-bottom: 20px;
  font-size: 13px;
  color: #606266;
}

.path-info code {
  background: #e4e7ed;
  padding: 2px 6px;
  border-radius: 3px;
  font-family: monospace;
  color: #409EFF;
}

.footer-info {
  margin-top: 20px;
  text-align: center;
}

.footer-info p {
  color: rgba(255, 255, 255, 0.8);
  font-size: 12px;
  margin: 0;
}
</style>
