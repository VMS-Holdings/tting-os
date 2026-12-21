-- CLI 의 출력을 어디까지 저장했는지. 앱 서버가 어느 줄에서 죽어도 다시 켰을 때 같은 줄을 두 번 적지 않는다.
-- cli_launch 는 CLI 를 띄울 때마다 새로 정하는 값, cli_pos 는 그 CLI 의 출력에서 마지막으로 저장한 자리.
ALTER TABLE chat_sessions ADD COLUMN cli_launch TEXT;
ALTER TABLE chat_sessions ADD COLUMN cli_pos INTEGER;
