-- 결과를 낸 Run 에 이어서 말했을 때의 자리(상태 · 확인 표시 · 끝낼까요 · 작업 폴더의 커밋). 답만 하고 끝나면 이 자리로 돌아간다.
ALTER TABLE runs ADD COLUMN before_reply TEXT;

-- 결과물에서 내린 때. 내린 파일은 다시 넘기기 전까지 목록에 없다.
ALTER TABLE previews ADD COLUMN hidden_at INTEGER;
