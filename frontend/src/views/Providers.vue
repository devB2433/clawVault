<template>
  <div class="providers">
    <el-card>
      <template #header>
        <div class="card-header">
          <span>Provider 列表</span>
          <el-button type="primary" @click="openCreateDialog">
            添加 Provider
          </el-button>
        </div>
      </template>

      <!-- 搜索栏 (G13) -->
      <div class="search-bar">
        <el-input
          v-model="searchQuery"
          placeholder="搜索名称或描述..."
          clearable
          style="width: 300px"
        >
          <template #prefix>
            <el-icon><Search /></el-icon>
          </template>
        </el-input>
        <el-select v-model="filterType" placeholder="筛选类型" clearable style="width: 160px; margin-left: 12px">
          <el-option label="全部类型" value="" />
          <el-option label="API Key" value="api_key" />
          <el-option label="用户名+密码" value="username_password" />
          <el-option label="Basic Auth" value="basic" />
          <el-option label="OAuth2" value="oauth2" />
          <el-option label="自定义" value="custom" />
        </el-select>
      </div>

      <el-table :data="filteredProviders" v-loading="loading">
        <el-table-column prop="name" label="名称" />
        <el-table-column prop="type" label="类型" width="140">
          <template #default="{ row }">
            <el-tag :type="typeTagColor(row.type)">{{ typeLabel(row.type) }}</el-tag>
          </template>
        </el-table-column>
        <el-table-column v-if="isServerMode" prop="scope" label="范围" width="90">
          <template #default="{ row }">
            <el-tag :type="(row as Provider).scope === 'shared' ? 'warning' : 'info'" size="small">
              {{ (row as Provider).scope === 'shared' ? '团队' : '个人' }}
            </el-tag>
          </template>
        </el-table-column>
        <el-table-column prop="description" label="描述" show-overflow-tooltip />
        <el-table-column prop="base_url" label="服务地址" show-overflow-tooltip />
        <el-table-column prop="created_at" label="创建时间" width="180" />
        <el-table-column label="操作" width="160">
          <template #default="{ row }">
            <el-button type="primary" size="small" link @click="openEditDialog(row)">
              编辑
            </el-button>
            <el-button type="danger" size="small" link @click="handleDelete(row)">
              删除
            </el-button>
          </template>
        </el-table-column>
      </el-table>
    </el-card>

    <!-- 创建 Dialog -->
    <el-dialog v-model="showCreateDialog" title="添加 Provider" width="520px" @close="resetCreateForm">
      <el-form :model="createForm" :rules="createRules" ref="createFormRef" label-width="100px">
        <el-form-item label="名称" prop="name">
          <el-input v-model="createForm.name" placeholder="例：github、jira-prod" />
        </el-form-item>
        <el-form-item label="类型" prop="type">
          <el-select v-model="createForm.type" style="width: 100%" @change="onCreateTypeChange">
            <el-option label="API Key / Token" value="api_key" />
            <el-option label="用户名 + 密码" value="username_password" />
            <el-option label="Basic Auth" value="basic" />
            <el-option label="OAuth 2.0 Token" value="oauth2" />
            <el-option label="自定义" value="custom" />
          </el-select>
        </el-form-item>

        <template v-if="isSimpleCreateType">
          <el-form-item label="凭证" prop="credential">
            <el-input
              v-model="createForm.credential"
              type="textarea"
              :rows="3"
              :placeholder="createCredentialPlaceholder"
            />
          </el-form-item>
        </template>
        <template v-else>
          <el-form-item label="用户名" prop="username">
            <el-input v-model="createForm.username" placeholder="登录用户名" />
          </el-form-item>
          <el-form-item label="密码" prop="password">
            <el-input v-model="createForm.password" type="password" placeholder="登录密码" show-password />
          </el-form-item>
        </template>

        <el-form-item label="描述">
          <el-input v-model="createForm.description" placeholder="可选备注" />
        </el-form-item>
        <el-form-item label="服务地址" prop="baseUrl">
          <el-input v-model="createForm.baseUrl" :placeholder="createForm.type === 'custom' ? '可选，例：https://example.com' : '必填，例：https://api.openai.com/v1'" />
        </el-form-item>
        <el-form-item v-if="isServerMode" label="范围">
          <el-radio-group v-model="createForm.scope">
            <el-radio label="personal">个人</el-radio>
            <el-radio label="shared">团队公用</el-radio>
          </el-radio-group>
        </el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="showCreateDialog = false">取消</el-button>
        <el-button type="primary" @click="handleCreate" :loading="submitting">创建</el-button>
      </template>
    </el-dialog>

    <!-- 编辑 Dialog (G14) -->
    <el-dialog v-model="showEditDialog" :title="`编辑 Provider：${editTarget?.name}`" width="520px" @close="resetEditForm">
      <el-alert type="info" :closable="false" style="margin-bottom: 16px">
        名称和类型不可修改，仅可更新凭证和描述。
      </el-alert>
      <el-form :model="editForm" :rules="editRules" ref="editFormRef" label-width="100px">
        <template v-if="isSimpleEditType">
          <el-form-item label="新凭证" prop="credential">
            <el-input
              v-model="editForm.credential"
              type="textarea"
              :rows="3"
              placeholder="留空则不修改凭证"
            />
          </el-form-item>
        </template>
        <template v-else>
          <el-form-item label="用户名" prop="username">
            <el-input v-model="editForm.username" placeholder="留空则不修改" />
          </el-form-item>
          <el-form-item label="密码" prop="password">
            <el-input v-model="editForm.password" type="password" placeholder="留空则不修改" show-password />
          </el-form-item>
        </template>
        <el-form-item label="描述">
          <el-input v-model="editForm.description" placeholder="留空则不修改" />
        </el-form-item>
        <el-form-item label="服务地址">
          <el-input v-model="editForm.baseUrl" placeholder="留空则不修改" />
        </el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="showEditDialog = false">取消</el-button>
        <el-button type="primary" @click="handleUpdate" :loading="submitting">保存</el-button>
      </template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { ref, reactive, computed, onMounted } from 'vue'
import { api } from '@/utils/api'
import { ElMessage, ElMessageBox } from 'element-plus'
import { Search } from '@element-plus/icons-vue'

interface Provider {
  name: string
  type: string
  description: string
  base_url: string
  created_at: string
  scope?: string
}

const loading = ref(false)
const submitting = ref(false)
const showCreateDialog = ref(false)
const showEditDialog = ref(false)
const providers = ref<Provider[]>([])
const createFormRef = ref()
const editFormRef = ref()
const isServerMode = ref(false)

// 搜索和筛选 (G13)
const searchQuery = ref('')
const filterType = ref('')

const filteredProviders = computed(() => {
  return providers.value.filter(p => {
    const matchesSearch = !searchQuery.value ||
      p.name.toLowerCase().includes(searchQuery.value.toLowerCase()) ||
      (p.description || '').toLowerCase().includes(searchQuery.value.toLowerCase())
    const matchesType = !filterType.value || p.type === filterType.value
    return matchesSearch && matchesType
  })
})

// 创建表单
const createForm = reactive({
  name: '',
  type: 'api_key',
  credential: '',
  username: '',
  password: '',
  description: '',
  baseUrl: '',
  scope: 'personal'
})

const isSimpleCreateType = computed(() => ['api_key', 'oauth2', 'custom'].includes(createForm.type))
const createCredentialPlaceholder = computed(() => {
  if (createForm.type === 'oauth2') return 'Access Token 或 Refresh Token'
  if (createForm.type === 'custom') return 'JSON 格式或任意文本凭证'
  return 'API Key 或 Token'
})

const createRules = computed(() => {
  const base: Record<string, unknown[]> = {
    name: [{ required: true, message: '请输入名称', trigger: 'blur' }],
    type: [{ required: true, message: '请选择类型', trigger: 'change' }],
  }
  // 非 custom 类型服务地址必填
  if (createForm.type !== 'custom') {
    base.baseUrl = [{ required: true, message: '请输入服务地址', trigger: 'blur' }]
  }
  if (isSimpleCreateType.value) {
    return { ...base, credential: [{ required: true, message: '请输入凭证', trigger: 'blur' }] }
  }
  return {
    ...base,
    username: [{ required: true, message: '请输入用户名', trigger: 'blur' }],
    password: [{ required: true, message: '请输入密码', trigger: 'blur' }],
  }
})

// 编辑表单 (G14)
const editTarget = ref<Provider | null>(null)
const editForm = reactive({
  credential: '',
  username: '',
  password: '',
  description: '',
  baseUrl: ''
})

const isSimpleEditType = computed(() =>
  !editTarget.value || ['api_key', 'oauth2', 'custom'].includes(editTarget.value.type)
)

const editRules = computed(() => ({}))

function typeLabel(type: string) {
  const map: Record<string, string> = {
    api_key: 'API Key',
    oauth2: 'OAuth2',
    basic: 'Basic Auth',
    username_password: '用户名+密码',
    custom: '自定义',
  }
  return map[type] || type
}

function typeTagColor(type: string) {
  const map: Record<string, string> = {
    api_key: 'primary',
    oauth2: 'success',
    basic: 'warning',
    username_password: 'info',
    custom: '',
  }
  return map[type] || ''
}

function onCreateTypeChange() {
  createForm.credential = ''
  createForm.username = ''
  createForm.password = ''
  createFormRef.value?.clearValidate()
}

function openCreateDialog() {
  resetCreateForm()
  showCreateDialog.value = true
}

function resetCreateForm() {
  createForm.name = ''
  createForm.type = 'api_key'
  createForm.credential = ''
  createForm.username = ''
  createForm.password = ''
  createForm.description = ''
  createForm.baseUrl = ''
  createForm.scope = 'personal'
  createFormRef.value?.clearValidate()
}

function openEditDialog(row: Provider) {
  editTarget.value = row
  editForm.credential = ''
  editForm.username = ''
  editForm.password = ''
  editForm.description = row.description || ''
  editForm.baseUrl = row.base_url || ''
  showEditDialog.value = true
}

function resetEditForm() {
  editTarget.value = null
  editForm.credential = ''
  editForm.username = ''
  editForm.password = ''
  editForm.description = ''
  editForm.baseUrl = ''
  editFormRef.value?.clearValidate()
}

async function loadProviders() {
  loading.value = true
  try {
    const [listRes, statusRes] = await Promise.all([
      api.get('/providers'),
      api.get('/vault/status').catch(() => ({ data: { mode: 'local' } }))
    ])
    providers.value = listRes.data.providers || []
    isServerMode.value = statusRes.data?.mode === 'server'
  } catch (error) {
    ElMessage.error('加载失败')
  } finally {
    loading.value = false
  }
}

async function handleCreate() {
  try {
    await createFormRef.value.validate()
    submitting.value = true

    const payload: Record<string, string> = {
      name: createForm.name,
      type: createForm.type,
      description: createForm.description,
    }
    if (createForm.baseUrl) payload.base_url = createForm.baseUrl
    if (isServerMode.value && createForm.scope === 'shared') payload.scope = 'shared'
    if (isSimpleCreateType.value) {
      payload.credential = createForm.credential
    } else {
      payload.username = createForm.username
      payload.password = createForm.password
    }

    await api.post('/providers', payload)
    ElMessage.success('创建成功')
    showCreateDialog.value = false
    loadProviders()
  } catch (error: any) {
    const msg = error.response?.data?.error || '创建失败'
    ElMessage.error(msg)
  } finally {
    submitting.value = false
  }
}

async function handleUpdate() {
  if (!editTarget.value) return
  submitting.value = true
  try {
    const payload: Record<string, string> = {}
    if (editForm.description !== editTarget.value.description) {
      payload.description = editForm.description
    }
    if (editForm.baseUrl !== (editTarget.value.base_url || '')) {
      payload.base_url = editForm.baseUrl
    }
    if (isSimpleEditType.value) {
      if (editForm.credential) payload.credential = editForm.credential
    } else {
      if (editForm.username) payload.username = editForm.username
      if (editForm.password) payload.password = editForm.password
    }

    if (isServerMode.value && editTarget.value.scope === 'shared') payload.scope = 'shared'
    await api.put(`/providers/${editTarget.value.name}`, payload)
    ElMessage.success('更新成功')
    showEditDialog.value = false
    loadProviders()
  } catch (error: any) {
    const msg = error.response?.data?.error || '更新失败'
    ElMessage.error(msg)
  } finally {
    submitting.value = false
  }
}

async function handleDelete(row: Provider) {
  try {
    await ElMessageBox.confirm(`确定要删除 Provider "${row.name}" 吗？`, '确认删除', { type: 'warning' })
    const params = row.scope === 'shared' ? { scope: 'shared' } : {}
    await api.delete(`/providers/${row.name}`, { params })
    ElMessage.success('删除成功')
    loadProviders()
  } catch {
    // 用户取消
  }
}

onMounted(() => {
  loadProviders()
})
</script>

<style scoped>
.providers {
  padding: 0;
}

.card-header {
  display: flex;
  justify-content: space-between;
  align-items: center;
}

.search-bar {
  display: flex;
  align-items: center;
  margin-bottom: 16px;
}
</style>
