<template>
  <div class="audit-log">
    <el-card>
      <template #header>
        <div class="card-header">
          <span>审计日志</span>
          <el-button @click="loadEvents">
            <el-icon><Refresh /></el-icon>
            刷新
          </el-button>
        </div>
      </template>
      
      <!-- 筛选条件 -->
      <div class="filters">
        <el-date-picker
          v-model="dateRange"
          type="daterange"
          range-separator="至"
          start-placeholder="开始日期"
          end-placeholder="结束日期"
          format="YYYY-MM-DD"
          value-format="YYYY-MM-DD"
          @change="loadEvents"
        />
        <el-select v-model="filterAction" placeholder="动作类型" clearable @change="loadEvents">
          <el-option label="全部" value="" />
          <el-option label="登录" value="login" />
          <el-option label="登出" value="logout" />
          <el-option label="创建 Provider" value="create_provider" />
          <el-option label="删除 Provider" value="delete_provider" />
          <el-option label="获取凭证" value="get_credential" />
          <el-option label="解锁保险库" value="unlock" />
          <el-option label="锁定保险库" value="lock" />
        </el-select>
      </div>
      
      <el-table :data="events" v-loading="loading">
        <el-table-column prop="timestamp" label="时间" width="180">
          <template #default="{ row }">
            {{ formatTime(row.timestamp) }}
          </template>
        </el-table-column>
        <el-table-column prop="action" label="动作" width="150">
          <template #default="{ row }">
            <el-tag :type="getActionType(row.action)">{{ getActionLabel(row.action) }}</el-tag>
          </template>
        </el-table-column>
        <el-table-column prop="provider" label="Provider" width="150">
          <template #default="{ row }">
            {{ row.provider || '-' }}
          </template>
        </el-table-column>
        <el-table-column prop="status" label="状态" width="100">
          <template #default="{ row }">
            <el-tag :type="row.status === 'success' ? 'success' : 'danger'">
              {{ row.status === 'success' ? '成功' : '失败' }}
            </el-tag>
          </template>
        </el-table-column>
        <el-table-column prop="ip" label="IP 地址" width="150" />
        <el-table-column prop="details" label="详情" show-overflow-tooltip />
      </el-table>
      
      <div class="pagination">
        <el-pagination
          v-model:current-page="page"
          v-model:page-size="pageSize"
          :total="total"
          :page-sizes="[10, 20, 50, 100]"
          layout="total, sizes, prev, pager, next"
          @size-change="loadEvents"
          @current-change="loadEvents"
        />
      </div>
    </el-card>
  </div>
</template>

<script setup lang="ts">
import { ref, onMounted } from 'vue'
import { api } from '@/utils/api'
import { ElMessage } from 'element-plus'
import { Refresh } from '@element-plus/icons-vue'

interface AuditEvent {
  id: string
  timestamp: string
  action: string
  provider?: string
  status: string
  ip?: string
  details?: string
}

const loading = ref(false)
const events = ref<AuditEvent[]>([])
const total = ref(0)
const page = ref(1)
const pageSize = ref(20)
const dateRange = ref<string[]>([])
const filterAction = ref('')

function formatTime(timestamp: string): string {
  return new Date(timestamp).toLocaleString('zh-CN')
}

function getActionType(action: string): string {
  const types: Record<string, string> = {
    login: 'primary',
    logout: 'info',
    create_provider: 'success',
    delete_provider: 'danger',
    get_credential: 'warning',
    unlock: 'primary',
    lock: 'info'
  }
  return types[action] || ''
}

function getActionLabel(action: string): string {
  const labels: Record<string, string> = {
    login: '登录',
    logout: '登出',
    create_provider: '创建 Provider',
    delete_provider: '删除 Provider',
    get_credential: '获取凭证',
    unlock: '解锁保险库',
    lock: '锁定保险库'
  }
  return labels[action] || action
}

async function loadEvents() {
  loading.value = true
  try {
    const params: Record<string, any> = {
      page: page.value,
      page_size: pageSize.value
    }
    
    if (filterAction.value) {
      params.action = filterAction.value
    }
    
    if (dateRange.value && dateRange.value.length === 2) {
      params.start_date = dateRange.value[0]
      params.end_date = dateRange.value[1]
    }
    
    const response = await api.get('/audit', { params })
    events.value = response.data.events || []
    total.value = response.data.total || 0
  } catch (error) {
    ElMessage.error('加载审计日志失败')
  } finally {
    loading.value = false
  }
}

onMounted(() => {
  loadEvents()
})
</script>

<style scoped>
.audit-log {
  padding: 0;
}

.card-header {
  display: flex;
  justify-content: space-between;
  align-items: center;
}

.filters {
  display: flex;
  gap: 16px;
  margin-bottom: 16px;
}

.pagination {
  margin-top: 16px;
  display: flex;
  justify-content: flex-end;
}
</style>
