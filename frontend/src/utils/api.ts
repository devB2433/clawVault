import axios from 'axios'

export const api = axios.create({
  baseURL: '/api',
  timeout: 30000,
  headers: {
    'Content-Type': 'application/json'
  }
})

// 请求拦截器
api.interceptors.request.use(
  (config) => {
    const token = localStorage.getItem('token')
    if (token) {
      config.headers.Authorization = `Bearer ${token}`
    }
    return config
  },
  (error) => {
    return Promise.reject(error)
  }
)

// 响应拦截器
api.interceptors.response.use(
  (response) => response,
  (error) => {
    if (error.response?.status === 401) {
      const url = error.config?.url || ''
      // 登录接口本身 401 不触发全局跳转，让组件自己处理
      const isAuthUrl = url.includes('/auth/login') || url.includes('/vault/init') || url.includes('/vault/unlock')
      if (!isAuthUrl) {
        localStorage.removeItem('token')
        localStorage.removeItem('sessionId')
        window.location.href = '/login'
      }
    }
    return Promise.reject(error)
  }
)
