import { defineStore } from 'pinia'
import { ref, computed } from 'vue'
import { api } from '@/utils/api'

export const useAuthStore = defineStore('auth', () => {
  const token = ref<string | null>(localStorage.getItem('token'))
  const sessionId = ref<string | null>(localStorage.getItem('sessionId'))
  const username = ref<string | null>(localStorage.getItem('username'))
  const isAdmin = ref(localStorage.getItem('isAdmin') === 'true')

  const isAuthenticated = computed(() => !!token.value)

  function setAuth(newToken: string, newSessionId: string, newUsername?: string, newIsAdmin?: boolean) {
    token.value = newToken
    sessionId.value = newSessionId
    localStorage.setItem('token', newToken)
    localStorage.setItem('sessionId', newSessionId)
    if (newUsername !== undefined) {
      username.value = newUsername
      if (newUsername != null) localStorage.setItem('username', newUsername)
      else localStorage.removeItem('username')
    }
    if (newIsAdmin !== undefined) {
      isAdmin.value = newIsAdmin
      localStorage.setItem('isAdmin', String(newIsAdmin))
    }
  }

  function clearAuth() {
    token.value = null
    sessionId.value = null
    username.value = null
    isAdmin.value = false
    localStorage.removeItem('token')
    localStorage.removeItem('sessionId')
    localStorage.removeItem('username')
    localStorage.removeItem('isAdmin')
  }

  async function login(passphrase: string, totpCode?: string) {
    const response = await api.post('/auth/login', {
      passphrase,
      totp_code: totpCode
    })
    
    setAuth(response.data.token, response.data.session_id)
  }

  async function logout() {
    try {
      await api.post('/auth/logout')
    } finally {
      clearAuth()
    }
  }

  async function fetchMe() {
    if (!token.value) return
    try {
      const res = await api.get('/users/me')
      if (res.data.username !== undefined) username.value = res.data.username
      if (res.data.is_admin !== undefined) {
        isAdmin.value = res.data.is_admin
        localStorage.setItem('isAdmin', String(res.data.is_admin))
      }
    } catch {
      // ignore
    }
  }

  return {
    token,
    sessionId,
    username,
    isAdmin,
    isAuthenticated,
    setAuth,
    clearAuth,
    login,
    logout,
    fetchMe
  }
})
