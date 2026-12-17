import { computed, ref, nextTick, toValue, type MaybeRefOrGetter } from 'vue'
import { groupState, rangeOf, updateSelection } from './selection'

export function useSelection(limit: MaybeRefOrGetter<number> = 100) {
  const chosen = ref<string[]>([])
  const marked = computed(() => new Set(chosen.value))
  const limited = ref(false)
  let anchor: string | undefined

  function state(ids: string[]) {
    return groupState(ids, marked.value)
  }
  function apply(ids: string[], checked: boolean) {
    const next = updateSelection(chosen.value, ids, checked, toValue(limit))
    chosen.value = next.ids
    limited.value = next.limited
  }
  function toggle(ids: string[]) {
    anchor = undefined
    apply(ids, state(ids) !== 'all')
  }
  function pick(event: MouseEvent, id: string, order: string[]) {
    const range = event.shiftKey ? rangeOf(order, anchor, id) : [id]
    apply(range, !marked.value.has(id))
    if (!event.shiftKey || range.length === 1) anchor = id
    const input = event.currentTarget
    if (input instanceof HTMLInputElement && limited.value) {
      void nextTick(() => {
        input.checked = marked.value.has(id)
      })
    }
  }
  function clear() {
    chosen.value = []
    anchor = undefined
    limited.value = false
  }
  return { chosen, marked, limited, state, pick, toggle, clear }
}
