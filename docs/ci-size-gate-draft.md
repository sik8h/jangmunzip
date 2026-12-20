# CI EXE 용량 경고 게이트 초안 (2026-12-20)

## 목적

Windows EXE가 제품 목표인 10MB에 가까워지기 전에 CI에서 조기에
알아차리기 위한 경고 게이트다. 이 문서는 `.github/workflows/ci.yml`
변경 초안이며, **ci.yml 자체는 수정하지 않았다.** 연동 앱에 workflows
권한이 없어 ci.yml 반영은 GitHub 브라우저 편집으로 해야 하고, 반영
자체도 별도 승인이 필요하다.

## 기준값

- 경고 기준: **9,000,000바이트(9.00MB, 십진 MB)** 를 초과하면 경고.
  PowerShell의 `1MB`는 1MiB(1,048,576바이트)이므로, 단위 혼동을 막기
  위해 기준은 바이트 숫자로 직접 적는다.
- 현재 실측: v0.1.1 Windows EXE 8,214,016바이트(8.21MB, 7.83MiB).
  경고 기준까지 785,984바이트 여유가 있다.
- Linux 바이너리(10,553,536바이트)는 플랫폼이 달라 이 게이트 대상이
  아니다. 게이트는 Windows 잡의 `target/release/jangmunzip.exe`만 본다.
- 경고만 하고 **CI를 실패시키지 않는다.** 기준을 넘어도 종료 코드는
  0이라 아티팩트 업로드가 그대로 진행된다. 10MB 초과 시 실패로
  바꾸는 하드 게이트는 별도 결정 사항이라 이 초안에 넣지 않았다.

## 변경 내용 (최소 diff)

기존 Windows 잡의 `Selftest and size` 단계 하나만 교체한다. 다른
단계·잡·권한은 건드리지 않는다.

현재 코드:

```yaml
      - name: Selftest and size
        shell: pwsh
        run: |
          .\target\release\jangmunzip.exe --selftest
          $size = (Get-Item .\target\release\jangmunzip.exe).Length
          "EXE size: $size bytes ($([math]::Round($size / 1MB, 2)) MB)" | Tee-Object -FilePath size.txt
```

교체안:

```yaml
      - name: Selftest and size
        shell: pwsh
        run: |
          .\target\release\jangmunzip.exe --selftest
          $size = (Get-Item .\target\release\jangmunzip.exe).Length
          $warningThresholdBytes = 9000000
          $status = if ($size -gt $warningThresholdBytes) { "WARNING" } else { "PASS" }
          $lines = @(
            "EXE size: $size bytes ($([math]::Round($size / 1000000, 2)) MB, $([math]::Round($size / 1MB, 2)) MiB)"
            "Warning threshold: $warningThresholdBytes bytes (9.00 MB)"
            "Size gate: $status"
          )
          $lines | Tee-Object -FilePath size.txt
          if ($env:GITHUB_STEP_SUMMARY) {
            @(
              "### EXE size gate"
              ""
              "| Item | Value |"
              "|---|---:|"
              "| jangmunzip.exe | $size bytes |"
              "| Warning threshold | $warningThresholdBytes bytes |"
              "| Status | $status |"
            ) | Out-File -FilePath $env:GITHUB_STEP_SUMMARY -Append -Encoding utf8
          }
          if ($status -eq "WARNING") {
            Write-Host "::warning title=EXE size gate::jangmunzip.exe is $size bytes and exceeds the $warningThresholdBytes-byte warning threshold."
          }
```

동작:

- `size.txt`(기존 아티팩트에 포함됨)에 바이트·MB·MiB, 기준값,
  PASS/WARNING이 함께 남는다. 기존 첫 줄의 "MB" 표기는 실제로는
  MiB 계산이라, MB와 MiB를 둘 다 적는 것으로 바로잡는다. 저장소
  안에서 `size.txt`를 파싱하는 코드는 찾지 못했다(grep 확인).
- GitHub 실행 요약(Step Summary)에 표가 남는다.
- 기준 초과 시 `::warning` 주석이 붙어 실행 화면과 PR 체크에
  경고로 표시되지만, 단계는 성공으로 끝난다.
- `--selftest`가 실패하면 기존과 동일하게 그 지점에서 단계가
  실패하고 용량 기록은 남지 않는다. 이 초안은 그 동작을 바꾸지
  않는다.

## 브라우저 반영 절차 (승인 후)

1. GitHub 저장소에서 `.github/workflows/ci.yml`을 열고 연필(편집)
   버튼을 누른다.
2. `Selftest and size` 단계 블록을 위 교체안으로 바꾼다.
3. 커밋 메시지는 예: `ci: warn when Windows EXE exceeds 9 MB`.
   main에 직접 커밋하면 push 트리거로 CI가 바로 돈다.
4. CI 실행 화면에서 확인한다: Windows 잡 성공, 실행 요약에
   "EXE size gate" 표 표시, 아티팩트 `jangmunzip-windows` 안
   `size.txt`에 세 줄 기록, 기준 이하이면 경고 주석 없음.

## 검증 계획

- 반영 직후 CI 1회 실행으로 PASS 경로(표·size.txt·경고 없음)를
  실측한다.
- WARNING 경로는 기준값을 임시로 1바이트로 낮춘 브랜치/PR에서
  한 번 확인한 뒤, 그 변경은 병합하지 않고 버리는 방법이 안전하다.
  (경고 주석이 뜨고도 잡이 성공으로 끝나는지 확인)
- 로컬에서는 PowerShell이 없어 스크립트 실행 검증은 못 했다.
  문법은 기존 단계와 같은 pwsh 문법을 따랐으나, 실측은 CI 첫
  실행이 기준이다.

## 롤백

문제가 있으면 해당 커밋을 되돌리거나, 브라우저 편집으로
`Selftest and size` 단계를 원래 코드로 복원하면 된다. 다른 단계에
영향이 없는 단일 단계 교체라 롤백 범위가 작다.

## 결정 대기

- 10MB(10,000,000바이트) 초과 시 CI 실패로 바꿀지 여부.
- 경고 기준을 9.00MB(십진)로 둘지 9MiB(9,437,184바이트)로 둘지.
  이 초안은 제품 문구 "10MB 이하"와 같은 십진 기준으로 잡았다.
