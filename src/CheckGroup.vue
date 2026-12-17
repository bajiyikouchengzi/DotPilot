<script setup lang="ts">
import { nextTick } from 'vue'
import type { SelectionState } from './selection'

const props = defineProps<{ state: SelectionState; label: string; disabled?: boolean }>()
const emit = defineEmits<{ toggle: [] }>()

async function change(event: Event) {
  const input = event.currentTarget as HTMLInputElement
  emit('toggle')
  // 浏览器点击时会清除半选态；遇到批量上限时需要显式还原。
  await nextTick()
  input.checked = props.state === 'all'
  input.indeterminate = props.state === 'some'
}
</script>
<template>
  <input
    class="multiCheck"
    type="checkbox"
    :checked="state === 'all'"
    :indeterminate="state === 'some'"
    :disabled="disabled"
    :aria-label="label"
    :title="label"
    @change="change"
  />
</template>
