[시안 HTML 규약]
- 파일 하나에 3안을 `<section data-anchor="option-a">` · `option-b` · `option-c` 로 나란히 둔다. 각 안 위에 한 줄 의도를 쓴다.
- 스크립트는 미리보기에서 지워진다 (`<script>` · `on*=` · `javascript:`). 상호작용은 정적 상태 여러 개로 보여 준다.
- 외부 이미지·폰트 URL 을 쓰지 않는다. 스타일은 `<style>` 하나에 토큰 변수로.
- 저장 위치: `{{preview_dir}}/preview.html` (폴더가 없으면 만든다).
