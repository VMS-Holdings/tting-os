-- AI 가 제목과 이유를 쓴 언어. 앱 언어와 다르면 다시 쓴다. 비어 있으면 이 열이 생기기 전에 쓴 것이다.
ALTER TABLE task_intake ADD COLUMN lang TEXT;
