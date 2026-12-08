module View.ScoreConfirm exposing (scoreConfirmModal)

import Html exposing (..)
import Html.Attributes exposing (class, style)
import Html.Events exposing (onClick)
import Types exposing (..)


{-| Confirmation overlay for a score the server held back: a non-BWF live
score, or a correction that wipes matches already played downstream.
-}
scoreConfirmModal : Sel -> Html Msg
scoreConfirmModal s =
    case s.confirmScore of
        Nothing ->
            text ""

        Just pending ->
            let
                ( title, confirmLabel ) =
                    case pending.submission.action of
                        LiveScore ->
                            ( "Score hors règles BWF", "Forcer ce score" )

                        ScoreCorrection ->
                            ( "Correction en cascade", "Corriger quand même" )
            in
            div
                [ style "position" "fixed"
                , style "inset" "0"
                , style "background" "rgba(0,0,0,.5)"
                , style "display" "flex"
                , style "align-items" "center"
                , style "justify-content" "center"
                , style "z-index" "1000"
                ]
                [ div [ class "panel", style "max-width" "26rem" ]
                    [ h2 [] [ text title ]
                    , p []
                        [ strong [] [ text (String.fromInt pending.submission.a ++ " – " ++ String.fromInt pending.submission.b) ]
                        , text " : "
                        , text pending.reason
                        ]
                    , div [ class "row", style "justify-content" "flex-end" ]
                        [ button [ class "secondary", onClick CancelScore ] [ text "Annuler" ]
                        , button [ onClick ConfirmScore ] [ text confirmLabel ]
                        ]
                    ]
                ]
