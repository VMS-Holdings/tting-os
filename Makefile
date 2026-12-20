.PHONY: tting

# 가장 새 릴리스를 /Applications/tting-task-manager.app 에 설치하고 이름이 바뀌기 전의 앱을 지운다 (macOS Apple Silicon)
tting:
	bash apps/scripts/install-latest.sh
