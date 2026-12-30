<script lang="ts">
  import { t } from "../i18n";
  import SignIn from "./SignIn.svelte";
</script>

<div class="spox-page-scroll min-h-0 flex-1 overflow-y-auto">
  <div class="flex min-h-full flex-col justify-center px-4 py-6">
    <SignIn title={t("Spox'a Hoş Geldin")} />
  </div>
</div>
