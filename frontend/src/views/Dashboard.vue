<template>
  <div class="dashboard">
    <el-row :gutter="20">
      <el-col :span="8">
        <el-card shadow="hover">
          <template #header>
            <span>保险库状态</span>
          </template>
          <div class="status-item">
            <span>初始化</span>
            <el-tag :type="vaultStatus.initialized ? 'success' : 'info'">
              {{ vaultStatus.initialized ? '已初始化' : '未初始化' }}
            </el-tag>
          </div>
          <div class="status-item">
            <span>解锁状态</span>
            <el-tag :type="vaultStatus.unlocked ? 'success' : 'warning'">
              {{ vaultStatus.unlocked ? '已解锁' : '已锁定' }}
            </el-tag>
          </div>
        </el-card>
      </el-col>
      
      <el-col :span="8">
        <el-card shadow="hover">
          <template #header>
            <span>Provider 统计</span>
          </template>
          <div class="stat-number">{{ providerCount }}</div>
          <div class="stat-label">已配置 Provider</div>
        </el-card>
      </el-col>
      
      <el-col :span="8">
        <el-card shadow="hover">
          <template #header>
            <span>快速操作</span>
          </template>
          <el-button type="primary" @click="$router.push('/providers')">
            管理 Provider
          </el-button>
          <el-button @click="handleLock" :disabled="!vaultStatus.unlocked">
            锁定保险库
          </el-button>
        </el-card>
      </el-col>
    </el-row>
  </div>
</template>

<script setup lang="ts">
import { ref, onMounted } from 'vue'
import { api } from '@/utils/api'
import { ElMessage } from 'element-plus'

const vaultStatus = ref({
  initialized: false,
  unlocked: false
})

const providerCount = ref(0)

async function loadStatus() {
  try {
    const response = await api.get('/vault/status')
    vaultStatus.value = response.data
  } catch (error) {
    console.error('Failed to load vault status:', error)
  }
}

async function loadProviders() {
  try {
    const response = await api.get('/providers')
    providerCount.value = response.data.total || 0
  } catch (error) {
    console.error('Failed to load providers:', error)
  }
}

async function handleLock() {
  try {
    await api.post('/vault/lock')
    vaultStatus.value.unlocked = false
    ElMessage.success('保险库已锁定')
  } catch (error) {
    ElMessage.error('锁定失败')
  }
}

onMounted(() => {
  loadStatus()
  loadProviders()
})
</script>

<style scoped>
.dashboard {
  padding: 0;
}

.status-item {
  display: flex;
  justify-content: space-between;
  align-items: center;
  padding: 10px 0;
  border-bottom: 1px solid #EBEEF5;
}

.status-item:last-child {
  border-bottom: none;
}

.stat-number {
  font-size: 36px;
  font-weight: bold;
  color: #409EFF;
  text-align: center;
}

.stat-label {
  text-align: center;
  color: #909399;
  margin-top: 8px;
}
</style>
